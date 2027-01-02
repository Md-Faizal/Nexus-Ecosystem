use crate::config::AppConfig;
use crate::db::{
    enqueue_mail_spool, get_setting, mark_mail_spool_sent, DbPool,
};
use lettre::message::header::ContentType;
use lettre::message::{MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use tracing::{error, info, warn};

/// Build an SMTP transport pointed at the configured host.
///
/// Priority:
///   1. User-set custom SMTP (notification_email + smtp_password in DB settings)
///   2. Config defaults → Stalwart Mail SMTP relay on port 587
///
/// TLS mode is controlled by `config.smtp_tls`:
///   "tls"      → implicit TLS (port 465)
///   "starttls" → STARTTLS upgrade (port 587)
///   "none"     → plain (only for trusted internal docker networks)
async fn build_transport_for(
    host: &str,
    port: u16,
    user: &str,
    pass: &str,
    tls_mode: &str,
) -> Result<AsyncSmtpTransport<Tokio1Executor>, String> {
    let transport = match tls_mode {
        "tls" => {
            let tls = TlsParameters::builder(host.to_string())
                .build()
                .map_err(|e| e.to_string())?;
            let builder = AsyncSmtpTransport::<Tokio1Executor>::relay(host)
                .map_err(|e| e.to_string())?
                .port(port)
                .tls(Tls::Wrapper(tls));
            if !user.is_empty() {
                builder.credentials(Credentials::new(user.to_string(), pass.to_string())).build()
            } else {
                builder.build()
            }
        }
        "none" => {
            warn!("SMTP_TLS=none: using unencrypted SMTP (internal Docker network only)");
            AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host)
                .port(port)
                .build()
        }
        _ => {
            let tls = TlsParameters::builder(host.to_string())
                .build()
                .map_err(|e| e.to_string())?;
            let builder = AsyncSmtpTransport::<Tokio1Executor>::relay(host)
                .map_err(|e| e.to_string())?
                .port(port)
                .tls(Tls::Required(tls));
            if !user.is_empty() {
                builder.credentials(Credentials::new(user.to_string(), pass.to_string())).build()
            } else {
                builder.build()
            }
        }
    };
    Ok(transport)
}

/// Returns (transport, destination_address).
pub async fn build_transport(
    config: &AppConfig,
    db: &DbPool,
) -> Result<(AsyncSmtpTransport<Tokio1Executor>, String), String> {
    // 1. User-configured SMTP override (stored in DB settings)
    let custom_email = get_setting(db, "notification_email").await;
    let custom_pass = get_setting(db, "smtp_password").await;

    if let (Some(email), Some(pass)) = (&custom_email, &custom_pass) {
        if email.contains('@') && !pass.trim().is_empty() {
            let transport = build_transport_for(
                "smtp.gmail.com", 587, email, pass, "starttls"
            ).await?;
            info!("Using custom SMTP via smtp.gmail.com for {}", email);
            return Ok((transport, email.clone()));
        }
    }

    // 2. Default: configured SMTP host (Stalwart Mail)
    let transport = build_transport_for(
        &config.smtp_host,
        config.smtp_port,
        &config.smtp_user,
        &config.smtp_pass,
        &config.smtp_tls,
    ).await?;

    let default_dest = get_setting(db, "report_recipient_email")
        .await
        .unwrap_or_else(|| "me@faizal.uk".into());

    info!("Using SMTP relay ({}:{}) — dest={}", config.smtp_host, config.smtp_port, default_dest);
    Ok((transport, default_dest))
}

/// Send email via Resend HTTP REST API over Port 443 (HTTPS)
/// Completely immune to OCI & GCP outbound port 25/587 blocks.
pub async fn send_via_resend(
    api_key: &str,
    sender_name: &str,
    sender_email: &str,
    recipient: &str,
    subject: &str,
    html_body: &str,
) -> Result<String, String> {
    send_via_resend_with_text(
        api_key,
        sender_name,
        sender_email,
        recipient,
        subject,
        html_body,
        None,
    )
    .await
}

async fn send_via_resend_with_text(
    api_key: &str,
    sender_name: &str,
    sender_email: &str,
    recipient: &str,
    subject: &str,
    html_body: &str,
    text_body: Option<&str>,
) -> Result<String, String> {
    let client = reqwest::Client::new();
    let recipients: Vec<String> = recipient
        .split(|c| c == ',' || c == ';' || c == ' ')
        .map(|s| s.trim().to_string())
        .filter(|s| s.contains('@'))
        .collect();

    if recipients.is_empty() {
        return Err("No valid recipient addresses provided for Resend".into());
    }

    let from_formatted = if !sender_name.trim().is_empty() {
        format!("{} <{}>", sender_name.trim(), sender_email.trim())
    } else {
        sender_email.trim().to_string()
    };

    let mut payload = serde_json::json!({
        "from": from_formatted,
        "to": recipients,
        "subject": subject,
        "html": html_body
    });
    if let Some(text_body) = text_body {
        payload["text"] = serde_json::Value::String(text_body.to_string());
    }

    let res = client
        .post("https://api.resend.com/emails")
        .header("Authorization", format!("Bearer {}", api_key.trim()))
        .header("Content-Type", "application/json")
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("Resend HTTP request failed: {}", e))?;

    let status = res.status();
    let body_text = res.text().await.unwrap_or_default();

    if status.is_success() {
        info!("Email successfully delivered via Resend API: {}", body_text);
        Ok(body_text)
    } else {
        Err(format!("Resend API error (HTTP {}): {}", status, body_text))
    }
}

/// Send email via standard SMTP transport (Stalwart / custom SMTP)
pub async fn send_via_smtp(
    config: &AppConfig,
    db: &DbPool,
    recipient: &str,
    subject: &str,
    html_body: &str,
) -> Result<(), String> {
    send_via_smtp_with_sender(config, db, recipient, subject, html_body, None).await
}

/// Send email via standard SMTP transport with an optional display name override.
pub async fn send_via_smtp_with_sender(
    config: &AppConfig,
    db: &DbPool,
    recipient: &str,
    subject: &str,
    html_body: &str,
    sender_name_override: Option<&str>,
) -> Result<(), String> {
    send_via_smtp_with_sender_and_text(
        config,
        db,
        recipient,
        subject,
        html_body,
        None,
        sender_name_override,
    )
    .await
}

async fn send_via_smtp_with_sender_and_text(
    config: &AppConfig,
    db: &DbPool,
    recipient: &str,
    subject: &str,
    html_body: &str,
    text_body: Option<&str>,
    sender_name_override: Option<&str>,
) -> Result<(), String> {
    let (transport, default_dest) = build_transport(config, db).await?;
    let raw_recipients = if !recipient.trim().is_empty() {
        recipient.trim()
    } else {
        &default_dest
    };

    let sender_name = sender_name_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&config.sender_name);
    let from_header = format!("\"{}\" <{}>", sender_name, config.sender_email);
    let mut builder = Message::builder()
        .from(from_header.parse().map_err(|e: lettre::address::AddressError| e.to_string())?)
        .subject(subject);

    let mut has_recipient = false;
    for token in raw_recipients.split(|c| c == ',' || c == ';' || c == ' ') {
        let t = token.trim();
        if t.contains('@') {
            if let Ok(addr) = t.parse::<lettre::Address>() {
                builder = builder.to(addr.into());
                has_recipient = true;
            }
        }
    }

    if !has_recipient {
        return Err(format!("No valid recipient addresses in '{}'", raw_recipients));
    }

    let email = match text_body {
        Some(text_body) => builder
            .multipart(
                MultiPart::alternative()
                    .singlepart(
                        SinglePart::builder()
                            .header(ContentType::TEXT_PLAIN)
                            .body(text_body.to_string()),
                    )
                    .singlepart(
                        SinglePart::builder()
                            .header(ContentType::TEXT_HTML)
                            .body(html_body.to_string()),
                    ),
            )
            .map_err(|e| e.to_string())?,
        None => builder
            .header(ContentType::TEXT_HTML)
            .body(html_body.to_string())
            .map_err(|e| e.to_string())?,
    };

    transport.send(email).await.map_err(|e| e.to_string())?;
    info!("Email successfully delivered via SMTP to {}", raw_recipients);
    Ok(())
}

/// Dispatch email through the Nexus Resilient Multi-Tier Engine:
///   Tier 1A: Resend Cloud HTTPS API (Port 443 - zero block risk)
///   Tier 1B: Primary SMTP Relay (Stalwart port 587 STARTTLS)
///   Tier 2:  Doomsday Local Mesh Spool (SQLite buffer + Reverse WS Drain)
pub async fn dispatch_resilient_email(
    config: &AppConfig,
    db: &DbPool,
    recipient: &str,
    subject: &str,
    html_body: String,
    message_type: &str,
    priority: i32,
) -> Result<(), String> {
    dispatch_resilient_email_with_sender(
        config,
        db,
        recipient,
        subject,
        html_body,
        message_type,
        priority,
        None,
    )
    .await
}

pub async fn dispatch_resilient_email_with_sender(
    config: &AppConfig,
    db: &DbPool,
    recipient: &str,
    subject: &str,
    html_body: String,
    message_type: &str,
    priority: i32,
    sender_name_override: Option<&str>,
) -> Result<(), String> {
    dispatch_resilient_email_with_sender_and_text(
        config,
        db,
        recipient,
        subject,
        html_body,
        None,
        message_type,
        priority,
        sender_name_override,
    )
    .await
}

async fn dispatch_resilient_email_with_sender_and_text(
    config: &AppConfig,
    db: &DbPool,
    recipient: &str,
    subject: &str,
    html_body: String,
    text_body: Option<String>,
    message_type: &str,
    priority: i32,
    sender_name_override: Option<&str>,
) -> Result<(), String> {
    let mail_id = uuid::Uuid::new_v4().to_string();
    let resolved_recipient = if recipient.trim().is_empty() {
        get_setting(db, "report_recipient_email")
            .await
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "me@faizal.uk".into())
    } else {
        recipient.trim().to_string()
    };
    let recipient = resolved_recipient.as_str();
    let effective_sender_name = sender_name_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&config.sender_name);

    // ── Tier 1A: Resend Cloud HTTPS API (Port 443) ───────────────────────────
    let mut cloud_errors = Vec::new();
    let encrypted_resend_key = get_setting(db, "resend_api_key_encrypted")
        .await
        .filter(|key| !key.trim().is_empty());
    let decrypted_resend_key = match encrypted_resend_key {
        Some(ciphertext) => match crate::secrets::decrypt_resend_api_key(&ciphertext) {
            Ok(key) => Some(key),
            Err(error) => {
                warn!("Could not decrypt encrypted Resend API key: {}", error);
                cloud_errors.push(format!("Resend encrypted key unavailable: {}", error));
                None
            }
        },
        None => None,
    };
    let resend_key = match decrypted_resend_key {
        Some(key) => Some(key),
        None if !config.resend_api_key.trim().is_empty() => Some(config.resend_api_key.clone()),
        None => get_setting(db, "resend_api_key")
            .await
            .filter(|key| !key.trim().is_empty()),
    };

    if let Some(ref api_key) = resend_key {
        match send_via_resend_with_text(
            api_key,
            effective_sender_name,
            &config.sender_email,
            recipient,
            subject,
            &html_body,
            text_body.as_deref(),
        )
        .await
        {
            Ok(_) => {
                let _ = mark_mail_spool_sent(db, &mail_id, "resend").await;
                return Ok(());
            }
            Err(e) => {
                warn!("Tier 1A (Resend) failed: {}. Falling back to Tier 1B (Stalwart SMTP)...", e);
                cloud_errors.push(format!("Resend: {}", e));
            }
        }
    } else {
        cloud_errors.push("Resend: unconfigured API key".into());
    }

    // ── Tier 1B: Primary SMTP Relay (Stalwart port 587) ─────────────────────
    match send_via_smtp_with_sender_and_text(
        config,
        db,
        recipient,
        subject,
        &html_body,
        text_body.as_deref(),
        Some(effective_sender_name),
    )
    .await
    {
        Ok(_) => {
            let _ = mark_mail_spool_sent(db, &mail_id, "stalwart_smtp").await;
            return Ok(());
        }
        Err(e) => {
            warn!("Tier 1B (SMTP Relay) failed: {}. Falling back to Tier 2 Doomsday Local Mesh Spool...", e);
            cloud_errors.push(format!("SMTP: {}", e));
            let combined_err = cloud_errors.join(" | ");

            // ── Tier 2: Doomsday Local Mesh Spool (SQLite Buffer) ────────────
            enqueue_mail_spool(
                db,
                &mail_id,
                recipient,
                subject,
                &html_body,
                text_body.as_deref(),
                message_type,
                priority,
                Some(&combined_err),
            )
            .await
            .map_err(|queue_error| {
                format!(
                    "Email delivery failed ({}) and durable queueing failed: {}",
                    combined_err, queue_error
                )
            })?;

            info!("Message '{}' safely buffered into SQLite mail_spool for local node mesh drain", mail_id);
            Ok(())
        }
    }
}

pub async fn send_contact_notification(
    config: &AppConfig,
    db: &DbPool,
    name: &str,
    sender_email: &str,
    subject: &str,
    content: &str,
    ip: &str,
) {
    let destination = get_setting(db, "report_recipient_email")
        .await
        .unwrap_or_else(|| "me@faizal.uk".into());

    let email_subject = format!("New Contact Message: {}", subject);
    let html_body = format!(
        r#"<div style="font-family:-apple-system,BlinkMacSystemFont,Segoe UI,Roboto,sans-serif;background:#0d0e12;color:#f3f4f6;padding:24px;border-radius:12px;border:1px solid #262626;">
            <h2 style="color:#89ff00;margin-top:0;">📬 New Message Received</h2>
            <p><strong>From:</strong> {} (&lt;{}&gt;)</p>
            <p><strong>Subject:</strong> {}</p>
            <p><strong>IP Address:</strong> {}</p>
            <hr style="border:0;border-top:1px solid #262626;margin:16px 0;" />
            <div style="background:#16181d;padding:16px;border-radius:8px;white-space:pre-wrap;line-height:1.5;">{}</div>
        </div>"#,
        name, sender_email, subject, ip, content
    );

    if let Err(e) = dispatch_resilient_email(
        config,
        db,
        &destination,
        &email_subject,
        html_body,
        "contact",
        2,
    )
    .await
    {
        error!("Failed to dispatch contact notification: {}", e);
    }
}

pub async fn send_report_email(
    config: &AppConfig,
    db: &DbPool,
    recipient: &str,
    subject: &str,
    html_body: String,
) -> Result<(), String> {
    dispatch_resilient_email(config, db, recipient, subject, html_body, "health_report", 3).await
}

/// Send high-priority Nexus Auth HTML emails with the Nexus Auth display name.
pub async fn send_auth_email(
    config: &AppConfig,
    db: &DbPool,
    recipient: &str,
    subject: &str,
    html_body: String,
    message_type: &str,
) -> Result<(), String> {
    let mut auth_config = config.clone();
    auth_config.sender_email = config.auth_sender_email.clone();
    dispatch_resilient_email_with_sender_and_text(
        &auth_config,
        db,
        recipient,
        subject,
        html_body,
        None,
        message_type,
        1,
        Some("Nexus Auth"),
    )
    .await
}

pub async fn send_auth_email_with_text(
    config: &AppConfig,
    db: &DbPool,
    recipient: &str,
    subject: &str,
    html_body: String,
    text_body: String,
    message_type: &str,
) -> Result<(), String> {
    let mut auth_config = config.clone();
    auth_config.sender_email = config.auth_sender_email.clone();
    dispatch_resilient_email_with_sender_and_text(
        &auth_config,
        db,
        recipient,
        subject,
        html_body,
        Some(text_body),
        message_type,
        1,
        Some("Nexus Auth"),
    )
    .await
}

pub async fn send_auto_reply(
    to_addr: &str,
    to_name: &str,
    from_name: &str,
    from_email: &str,
    reply_to: &str,
    orig_msg_id: Option<&str>,
    orig_subject: &str,
    html_body: &str,
    text_body: &str,
) -> Result<(), String> {
    let host = std::env::var("AUTO_RESPONDER_SMTP_HOST")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("AUTO_RESPONDER_HOST").ok().filter(|s| !s.trim().is_empty()))
        .unwrap_or_else(|| "mail.faizal.uk".to_string());
    let port: u16 = std::env::var("AUTO_RESPONDER_SMTP_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(465);
    let user = std::env::var("AUTO_RESPONDER_USER")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("SMTP_USER").ok().filter(|s| !s.trim().is_empty()))
        .ok_or_else(|| "AUTO_RESPONDER_USER is not configured".to_string())?;
    let pass = std::env::var("AUTO_RESPONDER_PASS")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("SMTP_PASS").ok().filter(|s| !s.trim().is_empty()))
        .ok_or_else(|| "AUTO_RESPONDER_PASS is not configured".to_string())?;
    let tls_sni = std::env::var("AUTO_RESPONDER_TLS_SNI")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| host.clone());

    let tls = TlsParameters::builder(tls_sni)
        .dangerous_accept_invalid_certs(true)
        .dangerous_accept_invalid_hostnames(true)
        .build()
        .map_err(|e| e.to_string())?;

    let transport = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&host)
        .port(port)
        .tls(Tls::Wrapper(tls))
        .credentials(Credentials::new(user, pass))
        .build();

    let from_name_clean = if from_name.trim().is_empty() {
        "Mohammad Faizal (Auto-Reply)"
    } else {
        from_name.trim()
    };
    let from_email_clean = if from_email.trim().is_empty() {
        "me@faizal.uk"
    } else {
        from_email.trim()
    };
    let reply_to_clean = if reply_to.trim().is_empty() {
        "me@faizal.uk"
    } else {
        reply_to.trim()
    };

    let from_header = format!("\"{}\" <{}>", from_name_clean, from_email_clean);
    let reply_to_header = format!("\"Mohammad Faizal\" <{}>", reply_to_clean);
    let to_header = if !to_name.is_empty() {
        format!("\"{}\" <{}>", to_name, to_addr)
    } else {
        to_addr.to_string()
    };

    let reply_subject = if orig_subject.trim().is_empty() {
        "Got your message! — Mohammad Faizal".to_string()
    } else if orig_subject.to_lowercase().starts_with("re:") {
        orig_subject.to_string()
    } else {
        format!("Re: {}", orig_subject)
    };

    let mut builder = Message::builder()
        .from(from_header.parse().map_err(|e: lettre::address::AddressError| e.to_string())?)
        .reply_to(reply_to_header.parse().map_err(|e: lettre::address::AddressError| e.to_string())?)
        .to(to_header.parse().map_err(|e: lettre::address::AddressError| e.to_string())?)
        .subject(reply_subject)
        .raw_header(lettre::message::header::HeaderValue::new(
            lettre::message::header::HeaderName::new_from_ascii_str("Auto-Submitted"),
            "auto-replied".to_string(),
        ))
        .raw_header(lettre::message::header::HeaderValue::new(
            lettre::message::header::HeaderName::new_from_ascii_str("Precedence"),
            "auto_reply".to_string(),
        ))
        .raw_header(lettre::message::header::HeaderValue::new(
            lettre::message::header::HeaderName::new_from_ascii_str("X-Auto-Response-Suppress"),
            "All".to_string(),
        ));

    if let Some(msg_id) = orig_msg_id {
        if !msg_id.is_empty() {
            builder = builder
                .header(lettre::message::header::InReplyTo::from(msg_id.to_string()))
                .header(lettre::message::header::References::from(msg_id.to_string()));
        }
    }

    let email = builder
        .multipart(
            MultiPart::alternative()
                .singlepart(SinglePart::plain(text_body.to_string()))
                .singlepart(SinglePart::html(html_body.to_string())),
        )
        .map_err(|e| e.to_string())?;

    transport.send(email).await.map_err(|e| e.to_string())?;
    info!("✅ Rust Auto-Responder: Dispatched acknowledgement to {}", to_addr);
    Ok(())
}

/// Binary attachment for manually composed emails sent from Admin → Mail → Compose.
#[derive(Debug, Clone)]
pub struct EmailAttachment {
    pub filename: String,
    pub content_type: String,
    pub data: Vec<u8>,
    /// When set, sent as an inline CID resource (`<img src="cid:...">`).
    pub content_id: Option<String>,
}

/// Sends a manually composed email via Stalwart SMTPS (with optional attachments
/// and without auto-reply suppression headers or forced `Re:` subject prefixes).
pub async fn send_custom_email(
    to_addrs: &[String],
    cc_addrs: &[String],
    bcc_addrs: &[String],
    from_name: &str,
    from_email: &str,
    reply_to: &str,
    orig_msg_id: Option<&str>,
    subject: &str,
    html_body: &str,
    text_body: &str,
    attachments: &[EmailAttachment],
) -> Result<(), String> {
    let host = std::env::var("AUTO_RESPONDER_SMTP_HOST")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("AUTO_RESPONDER_HOST").ok().filter(|s| !s.trim().is_empty()))
        .unwrap_or_else(|| "mail.faizal.uk".to_string());
    let port: u16 = std::env::var("AUTO_RESPONDER_SMTP_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(465);
    let user = std::env::var("AUTO_RESPONDER_USER")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("SMTP_USER").ok().filter(|s| !s.trim().is_empty()))
        .ok_or_else(|| "AUTO_RESPONDER_USER is not configured".to_string())?;
    let pass = std::env::var("AUTO_RESPONDER_PASS")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("SMTP_PASS").ok().filter(|s| !s.trim().is_empty()))
        .ok_or_else(|| "AUTO_RESPONDER_PASS is not configured".to_string())?;
    let tls_sni = std::env::var("AUTO_RESPONDER_TLS_SNI")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| host.clone());

    let tls = TlsParameters::builder(tls_sni)
        .dangerous_accept_invalid_certs(true)
        .dangerous_accept_invalid_hostnames(true)
        .build()
        .map_err(|e| e.to_string())?;

    let transport = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&host)
        .port(port)
        .tls(Tls::Wrapper(tls))
        .credentials(Credentials::new(user, pass))
        .build();

    let from_name_clean = if from_name.trim().is_empty() { "Mohammad Faizal" } else { from_name.trim() };
    let from_email_clean = if from_email.trim().is_empty() { "me@faizal.uk" } else { from_email.trim() };
    let reply_to_clean = if reply_to.trim().is_empty() { "me@faizal.uk" } else { reply_to.trim() };

    let mut builder = Message::builder()
        .from(
            format!("\"{}\" <{}>", from_name_clean, from_email_clean)
                .parse()
                .map_err(|e: lettre::address::AddressError| e.to_string())?,
        )
        .reply_to(
            format!("\"{}\" <{}>", from_name_clean, reply_to_clean)
                .parse()
                .map_err(|e: lettre::address::AddressError| e.to_string())?,
        )
        .subject(subject);

    for addr in to_addrs {
        builder = builder.to(addr
            .parse()
            .map_err(|e: lettre::address::AddressError| format!("Invalid To address '{addr}': {e}"))?);
    }
    for addr in cc_addrs {
        builder = builder.cc(addr
            .parse()
            .map_err(|e: lettre::address::AddressError| format!("Invalid Cc address '{addr}': {e}"))?);
    }
    for addr in bcc_addrs {
        builder = builder.bcc(addr
            .parse()
            .map_err(|e: lettre::address::AddressError| format!("Invalid Bcc address '{addr}': {e}"))?);
    }

    if let Some(msg_id) = orig_msg_id.filter(|s| !s.trim().is_empty()) {
        builder = builder
            .header(lettre::message::header::InReplyTo::from(msg_id.to_string()))
            .header(lettre::message::header::References::from(msg_id.to_string()));
    }

    let (inline_atts, regular_atts): (Vec<&EmailAttachment>, Vec<&EmailAttachment>) =
        attachments.iter().partition(|a| a.content_id.is_some());

    let html_part: SinglePart = SinglePart::html(html_body.to_string());
    let alt = if inline_atts.is_empty() {
        MultiPart::alternative()
            .singlepart(SinglePart::plain(text_body.to_string()))
            .singlepart(html_part)
    } else {
        let mut related = MultiPart::related().singlepart(html_part);
        for att in inline_atts {
            let ct = ContentType::parse(&att.content_type)
                .unwrap_or_else(|_| ContentType::parse("application/octet-stream").expect("valid ct"));
            let cid = att.content_id.clone().unwrap_or_else(|| att.filename.clone());
            related = related.singlepart(
                lettre::message::Attachment::new_inline(cid).body(att.data.clone(), ct),
            );
        }
        MultiPart::alternative()
            .singlepart(SinglePart::plain(text_body.to_string()))
            .multipart(related)
    };

    let email = if regular_atts.is_empty() {
        builder.multipart(alt).map_err(|e| e.to_string())?
    } else {
        let mut mixed = MultiPart::mixed().multipart(alt);
        for att in regular_atts {
            let ct = ContentType::parse(&att.content_type)
                .unwrap_or_else(|_| ContentType::parse("application/octet-stream").expect("valid ct"));
            mixed = mixed.singlepart(
                lettre::message::Attachment::new(att.filename.clone()).body(att.data.clone(), ct),
            );
        }
        builder.multipart(mixed).map_err(|e| e.to_string())?
    };

    transport.send(email).await.map_err(|e| e.to_string())?;
    info!(
        "Dispatched custom branded email to {:?} (cc={}, bcc={}, {} attachment(s))",
        to_addrs,
        cc_addrs.len(),
        bcc_addrs.len(),
        attachments.len()
    );
    Ok(())
}
