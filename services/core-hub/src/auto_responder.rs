use crate::db::{
    is_mail_responder_cooldown, log_mail_responder_event, record_mail_responder_reply,
};
use crate::mailer::send_auto_reply;
use crate::routes::auto_responder_api::{
    load_auto_responder_config, render_email_html, render_email_txt, AutoResponderConfig,
};
use crate::state::SharedState;
use rustls_pki_types::ServerName;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio_rustls::{rustls, TlsConnector};
use tracing::{error, info, warn};

#[derive(Debug)]
struct DangerSkipCertVerifier;

impl rustls::client::danger::ServerCertVerifier for DangerSkipCertVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &rustls_pki_types::CertificateDer<'_>,
        _intermediates: &[rustls_pki_types::CertificateDer<'_>],
        _server_name: &rustls_pki_types::ServerName<'_>,
        _ocsp_response: &[u8],
        _now: rustls_pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &rustls_pki_types::CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &rustls_pki_types::CertificateDer<'_>,
        _dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        vec![
            rustls::SignatureScheme::RSA_PKCS1_SHA256,
            rustls::SignatureScheme::RSA_PSS_SHA256,
            rustls::SignatureScheme::ECDSA_NISTP256_SHA256,
            rustls::SignatureScheme::ED25519,
        ]
    }
}

pub fn start_auto_responder(state: SharedState) {
    let _ = rustls::crypto::ring::default_provider().install_default();

    tokio::spawn(async move {
        info!("Native Rust Auto-Responder: Initialized (leader-gated, backoff on errors)");
        // Initial pause to allow database, quorum, and mailserver to settle
        tokio::time::sleep(std::time::Duration::from_secs(12)).await;

        let mut consecutive_errors: u32 = 0;
        loop {
            if !crate::quorum::is_local_leader(&state, "cluster_leader").await {
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                continue;
            }
            match check_inbox_and_reply(&state).await {
                Ok(_) => {
                    consecutive_errors = 0;
                    tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                }
                Err(e) => {
                    consecutive_errors = consecutive_errors.saturating_add(1);
                    let backoff_secs = (15u64 * (1u64 << consecutive_errors.min(5))).min(300);
                    if consecutive_errors == 1 || consecutive_errors % 5 == 0 {
                        warn!(
                            "Rust Auto-Responder notice (attempt {}, next retry in {}s): {}",
                            consecutive_errors, backoff_secs, e
                        );
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(backoff_secs)).await;
                }
            }
        }
    });
}

async fn check_inbox_and_reply(
    state: &SharedState,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let client_config = rustls::ClientConfig::builder_with_provider(
        rustls::crypto::ring::default_provider().into(),
    )
    .with_safe_default_protocol_versions()
    .map_err(|e| format!("Failed to set TLS protocol versions: {}", e))?
    .dangerous()
    .with_custom_certificate_verifier(Arc::new(DangerSkipCertVerifier))
    .with_no_client_auth();

    let imap_host = std::env::var("AUTO_RESPONDER_IMAP_HOST")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("AUTO_RESPONDER_HOST").ok().filter(|s| !s.trim().is_empty()))
        .unwrap_or_else(|| "mail.faizal.uk".to_string());
    let imap_port: u16 = std::env::var("AUTO_RESPONDER_IMAP_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(993);
    let imap_user = std::env::var("AUTO_RESPONDER_USER")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("SMTP_USER").ok().filter(|s| !s.trim().is_empty()))
        .ok_or("AUTO_RESPONDER_USER is not configured")?;
    let imap_pass = std::env::var("AUTO_RESPONDER_PASS")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("SMTP_PASS").ok().filter(|s| !s.trim().is_empty()))
        .ok_or("AUTO_RESPONDER_PASS is not configured")?;
    let tls_server_name = std::env::var("AUTO_RESPONDER_TLS_SNI")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| imap_host.clone());

    let connector = TlsConnector::from(Arc::new(client_config));
    let stream = TcpStream::connect((imap_host.as_str(), imap_port)).await?;
    let domain = ServerName::try_from(tls_server_name)
        .map_err(|e| format!("Invalid DNS name: {}", e))?;
    let tls_stream = connector.connect(domain, stream).await?;

    let (reader, mut writer) = tokio::io::split(tls_stream);
    let mut reader = BufReader::new(reader);

    // 1. Read IMAP Greeting
    let mut line = String::new();
    reader.read_line(&mut line).await?;
    if !line.starts_with("* OK") {
        return Err(format!("Unexpected IMAP greeting: {}", line).into());
    }

    // 2. Authenticate (quoted IMAP strings safely handle special characters)
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let login_cmd = format!("A01 LOGIN \"{}\" \"{}\"\r\n", esc(&imap_user), esc(&imap_pass));
    writer.write_all(login_cmd.as_bytes()).await?;
    writer.flush().await?;

    let mut logged_in = false;
    loop {
        line.clear();
        if reader.read_line(&mut line).await? == 0 {
            break;
        }
        if line.starts_with("A01 OK") {
            logged_in = true;
            break;
        } else if line.starts_with("A01 NO") || line.starts_with("A01 BAD") {
            return Err(format!("IMAP Login failed: {}", line).into());
        }
    }
    if !logged_in {
        return Err("IMAP session closed during login".into());
    }

    // 3. SELECT INBOX
    writer.write_all(b"A02 SELECT INBOX\r\n").await?;
    writer.flush().await?;

    loop {
        line.clear();
        if reader.read_line(&mut line).await? == 0 {
            break;
        }
        if line.starts_with("A02 OK") {
            break;
        } else if line.starts_with("A02 NO") || line.starts_with("A02 BAD") {
            return Err(format!("IMAP SELECT failed: {}", line).into());
        }
    }

    // 4. SEARCH UNSEEN
    writer.write_all(b"A03 SEARCH UNSEEN\r\n").await?;
    writer.flush().await?;

    let mut unseen_ids = Vec::new();
    loop {
        line.clear();
        if reader.read_line(&mut line).await? == 0 {
            break;
        }
        if line.starts_with("* SEARCH") {
            for token in line["* SEARCH".len()..].split_whitespace() {
                if let Ok(id) = token.parse::<u32>() {
                    unseen_ids.push(id);
                }
            }
        } else if line.starts_with("A03 OK") {
            break;
        } else if line.starts_with("A03 NO") || line.starts_with("A03 BAD") {
            return Err(format!("IMAP SEARCH failed: {}", line).into());
        }
    }

    if unseen_ids.is_empty() {
        let _ = writer.write_all(b"A99 LOGOUT\r\n").await;
        let _ = writer.flush().await;
        return Ok(());
    }

    info!(
        "🦀 Rust Auto-Responder: Found {} unseen message(s) in me@faizal.uk inbox",
        unseen_ids.len()
    );

    // Load runtime config from DB (enabled flag, cooldown, copy, etc.)
    let ar_config = load_auto_responder_config(&state.db).await;

    // Respect master on/off toggle
    if ar_config.enabled.to_lowercase() != "true" {
        info!("⏸ Rust Auto-Responder: Paused via admin panel (auto_responder_enabled=false). Skipping replies.");
        let _ = writer.write_all(b"A99 LOGOUT\r\n").await;
        let _ = writer.flush().await;
        return Ok(());
    }

    // 5. Process each unseen message
    for id in unseen_ids {
        let tag = format!("F{:03}", id % 900);
        let cmd = format!(
            "{} FETCH {} (BODY.PEEK[HEADER.FIELDS (FROM SUBJECT MESSAGE-ID IN-REPLY-TO REFERENCES AUTO-SUBMITTED PRECEDENCE LIST-ID LIST-UNSUBSCRIBE X-AUTOREPLY)])\r\n",
            tag, id
        );
        writer.write_all(cmd.as_bytes()).await?;
        writer.flush().await?;

        let mut header_lines = Vec::new();
        loop {
            line.clear();
            if reader.read_line(&mut line).await? == 0 {
                break;
            }
            if line.starts_with(&tag) {
                break;
            }
            header_lines.push(line.clone());
        }

        let headers = parse_headers(&header_lines);
        let sender_email = headers.from_email.to_lowercase();
        let sender_name = headers.from_name.clone();
        let subject = headers.subject.clone();
        let msg_id = headers.message_id.clone().unwrap_or_default();

        if sender_email.is_empty() {
            continue;
        }

        // Auto-record every incoming sender in the Contact Book
        crate::routes::mail_contacts_api::record_incoming_contact(
            &state.db,
            &sender_email,
            &sender_name,
            &subject,
        )
        .await;

        // Check Suppression
        let (suppressed, reason) = evaluate_suppression(&headers, &sender_email, state, &ar_config).await;
        if suppressed {
            info!(
                "⏩ Rust Auto-Responder: Suppressed reply to '{}' (Reason: {})",
                sender_email, reason
            );
            let _ = log_mail_responder_event(
                &state.db,
                &msg_id,
                &sender_email,
                &subject,
                &format!("DROPPED: {}", reason),
            )
            .await;

            // Mark seen to prevent re-processing
            let store_tag = format!("S{:03}", id % 900);
            let store_cmd = format!("{} STORE {} +FLAGS (\\Seen)\r\n", store_tag, id);
            let _ = writer.write_all(store_cmd.as_bytes()).await;
            let _ = writer.flush().await;
            continue;
        }

        info!(
            "⚡ Rust Auto-Responder: Processing auto-reply for '{}' (Subject: '{}')",
            sender_email, subject
        );

        // Render template with DB config + recipient email substitution
        let html = render_email_html(&ar_config, &sender_email);
        let txt = render_email_txt(&ar_config, &sender_email);

        // Dispatch via Lettre SMTP
        match send_auto_reply(
            &sender_email,
            &sender_name,
            &ar_config.from_name,
            &ar_config.from_email,
            &ar_config.reply_to,
            if msg_id.is_empty() { None } else { Some(&msg_id) },
            &subject,
            &html,
            &txt,
        )
        .await
        {
            Ok(_) => {
                let _ = record_mail_responder_reply(&state.db, &sender_email).await;
                crate::routes::mail_contacts_api::record_contact_replied(&state.db, &sender_email).await;
                let _ = log_mail_responder_event(
                    &state.db,
                    &msg_id,
                    &sender_email,
                    &subject,
                    "REPLIED",
                )
                .await;
            }
            Err(e) => {
                error!(
                    "❌ Rust Auto-Responder: Failed to dispatch reply to {}: {}",
                    sender_email, e
                );
            }
        }

        // Mark message as \Seen in IMAP
        let store_tag = format!("S{:03}", id % 900);
        let store_cmd = format!("{} STORE {} +FLAGS (\\Seen)\r\n", store_tag, id);
        let _ = writer.write_all(store_cmd.as_bytes()).await;
        let _ = writer.flush().await;
    }

    let _ = writer.write_all(b"A99 LOGOUT\r\n").await;
    let _ = writer.flush().await;
    Ok(())
}

#[derive(Default)]
struct ParsedHeaders {
    from_email: String,
    from_name: String,
    subject: String,
    message_id: Option<String>,
    in_reply_to: Option<String>,
    auto_submitted: Option<String>,
    precedence: Option<String>,
    is_list: bool,
}

fn parse_headers(lines: &[String]) -> ParsedHeaders {
    let mut parsed = ParsedHeaders::default();

    for line in lines {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();

        if lower.starts_with("from:") {
            let val = trimmed["from:".len()..].trim();
            if let Some(start) = val.find('<') {
                if let Some(end) = val[start..].find('>') {
                    parsed.from_email = val[start + 1..start + end].trim().to_string();
                    parsed.from_name = val[..start].trim().trim_matches('"').to_string();
                }
            }
            if parsed.from_email.is_empty() {
                parsed.from_email = val.trim_matches('"').to_string();
            }
        } else if lower.starts_with("subject:") {
            parsed.subject = trimmed["subject:".len()..].trim().to_string();
        } else if lower.starts_with("message-id:") {
            parsed.message_id = Some(trimmed["message-id:".len()..].trim().to_string());
        } else if lower.starts_with("in-reply-to:") {
            parsed.in_reply_to = Some(trimmed["in-reply-to:".len()..].trim().to_string());
        } else if lower.starts_with("auto-submitted:") {
            parsed.auto_submitted = Some(trimmed["auto-submitted:".len()..].trim().to_string());
        } else if lower.starts_with("precedence:") {
            parsed.precedence = Some(trimmed["precedence:".len()..].trim().to_string());
        } else if lower.starts_with("list-id:")
            || lower.starts_with("list-unsubscribe:")
            || lower.starts_with("x-autoreply:")
        {
            parsed.is_list = true;
        }
    }

    parsed
}

async fn evaluate_suppression(
    headers: &ParsedHeaders,
    sender: &str,
    state: &SharedState,
    ar_config: &AutoResponderConfig,
) -> (bool, &'static str) {
    let sender_lower = sender.to_lowercase();

    // -1. Contact Book per-contact override (highest priority)
    match crate::routes::mail_contacts_api::get_contact_reply_mode(&state.db, &sender_lower)
        .await
        .as_deref()
    {
        Some("never") => return (true, "Disabled via Contact Book setting"),
        Some("always") => return (false, "Approved (Contact Book override)"),
        _ => {}
    }

    // 0. Never Auto-Reply List (Exclusions)
    for entry in ar_config.blacklist.split(|c| c == ',' || c == '\n' || c == ';') {
        let trimmed = entry.trim().to_lowercase();
        if !trimmed.is_empty() {
            if trimmed.starts_with('@') && sender_lower.ends_with(&trimmed) {
                return (true, "Excluded from auto-reply (domain in Never-Reply list)");
            } else if sender_lower == trimmed {
                return (true, "Excluded from auto-reply (address in Never-Reply list)");
            }
        }
    }

    // 1. Whitelist Check (bypasses self/bulk/cooldown if matched)
    let is_whitelisted = ar_config.whitelist.split(|c| c == ',' || c == '\n' || c == ';').any(|entry| {
        let trimmed = entry.trim().to_lowercase();
        if trimmed.is_empty() {
            false
        } else if trimmed.starts_with('@') {
            sender_lower.ends_with(&trimmed)
        } else {
            sender_lower == trimmed
        }
    });

    if is_whitelisted {
        info!("⭐ Rust Auto-Responder: Sender '{}' is whitelisted", sender_lower);
        return (false, "Approved (Whitelisted)");
    }

    // 2. Never reply to self (if suppress_self enabled)
    if ar_config.suppress_self.to_lowercase() == "true" {
        if sender_lower == "me@faizal.uk" || sender_lower.ends_with("@faizal.uk") {
            return (true, "Self or internal domain sender");
        }
    }

    // 3. Drop common automated / DMARC / bounce / system bot patterns
    if crate::routes::mail_contacts_api::is_automated_sender(&sender_lower) {
        return (true, "Automated or system notification sender");
    }

    // 4. RFC 3834 Loop Prevention & Bulk Suppression
    if let Some(ref auto) = headers.auto_submitted {
        if !auto.eq_ignore_ascii_case("no") {
            return (true, "Auto-Submitted header present");
        }
    }

    if ar_config.suppress_bulk.to_lowercase() == "true" {
        if let Some(ref prec) = headers.precedence {
            let prec_lower = prec.to_lowercase();
            if prec_lower.contains("bulk")
                || prec_lower.contains("list")
                || prec_lower.contains("junk")
                || prec_lower.contains("auto_reply")
            {
                return (true, "Precedence bulk/list/junk/auto_reply");
            }
        }

        if headers.is_list {
            return (true, "Mailing list or newsletter header detected");
        }
    }

    // 5. Do not reply to threads with in-reply-to (prevents ping-pong loops)
    if headers.in_reply_to.is_some() {
        return (true, "Existing thread in-reply-to present");
    }

    // 6. Cooldown Check (configurable via admin, default 7 days)
    let cooldown_days: i64 = ar_config.cooldown_days.parse().unwrap_or(7);
    if is_mail_responder_cooldown(&state.db, &sender_lower, cooldown_days).await {
        return (true, "Within cooldown window");
    }

    (false, "Approved")
}
