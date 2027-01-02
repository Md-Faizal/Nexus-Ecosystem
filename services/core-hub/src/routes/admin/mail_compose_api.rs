//! Shared Branded Email Shell & Manual Compose API.
//!
//! Reuses the exact `faizal.uk` header (top pixelated bar + FZ logo + name) and
//! footer (FZ logo + `This email was sent to ...` + footer note + dynamic year +
//! bottom pixelated bar) with optional pill badge and hero banner slots.

use crate::mailer::{send_custom_email, EmailAttachment};
use crate::routes::auto_responder_api::load_auto_responder_config;
use crate::routes::mail_contacts_api::record_incoming_contact;
use crate::state::SharedState;
use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use chrono::{Datelike, Utc};
use serde::Deserialize;
use tracing::{error, info};

const MAX_ATTACHMENTS: usize = 10;
const MAX_TOTAL_ATTACHMENT_BYTES: usize = 10 * 1024 * 1024; // 10 MiB

fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Converts lightweight Markdown / plain text into safe, email-client-ready HTML.
/// Supports: `#`/`##` headings, `**bold**`, `*italic*`, `` `code` ``, `[text](url)`,
/// `- ` bullet lists, `> ` blockquotes, and paragraph breaks.
pub fn markdown_to_email_html(raw: &str) -> String {
    let mut html = String::new();
    let mut in_list = false;

    let close_list = |buf: &mut String, flag: &mut bool| {
        if *flag {
            buf.push_str("</ul>\n");
            *flag = false;
        }
    };

    for block in raw.replace("\r\n", "\n").split('\n') {
        let trimmed = block.trim();
        if trimmed.is_empty() {
            close_list(&mut html, &mut in_list);
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            if !in_list {
                html.push_str("<ul style=\"margin: 0 0 16px 0; padding-left: 20px; color: #2d3139; font-size: 15.5px; line-height: 1.65;\">\n");
                in_list = true;
            }
            html.push_str(&format!(
                "<li style=\"margin: 0 0 6px 0;\">{}</li>\n",
                render_inline(rest)
            ));
            continue;
        }

        close_list(&mut html, &mut in_list);

        if let Some(rest) = trimmed.strip_prefix("## ") {
            html.push_str(&format!(
                "<h2 style=\"margin: 20px 0 10px 0; font-family: 'Inter', Arial, sans-serif; font-size: 20px; font-weight: 800; color: #111111; letter-spacing: -0.4px; line-height: 1.25;\">{}</h2>\n",
                render_inline(rest)
            ));
        } else if let Some(rest) = trimmed.strip_prefix("# ") {
            html.push_str(&format!(
                "<h1 style=\"margin: 8px 0 14px 0; font-family: 'Inter', Arial, sans-serif; font-size: 28px; font-weight: 800; color: #111111; letter-spacing: -1px; line-height: 1.2;\">{}</h1>\n",
                render_inline(rest)
            ));
        } else if let Some(rest) = trimmed.strip_prefix("> ") {
            html.push_str(&format!(
                "<blockquote style=\"margin: 14px 0; padding: 12px 16px; border-left: 3px solid #1A1AE8; background-color: #f6f5fa; border-radius: 0 8px 8px 0; color: #2d3139; font-size: 15px; line-height: 1.6;\">{}</blockquote>\n",
                render_inline(rest)
            ));
        } else {
            html.push_str(&format!(
                "<p style=\"margin: 0 0 14px 0; color: #2d3139; font-size: 15.5px; line-height: 1.65;\">{}</p>\n",
                render_inline(trimmed)
            ));
        }
    }

    close_list(&mut html, &mut in_list);
    html
}

fn render_inline(input: &str) -> String {
    // Escape HTML first so user input can never inject raw scripts/tags.
    let mut s = escape_html(input);

    // Inline images: ![alt](cid:... | https://... | http://...)
    let mut img_out = String::new();
    let mut img_rest = s.as_str();
    while let Some(open) = img_rest.find("![") {
        img_out.push_str(&img_rest[..open]);
        let after_open = &img_rest[open + 2..];
        if let Some(mid) = after_open.find("](") {
            let alt = &after_open[..mid];
            let after_mid = &after_open[mid + 2..];
            if let Some(close) = after_mid.find(')') {
                let url = after_mid[..close].trim();
                let safe_img = url.starts_with("cid:")
                    || url.starts_with("https://")
                    || url.starts_with("http://");
                if safe_img {
                    img_out.push_str(&format!(
                        "<img src=\"{url}\" alt=\"{alt}\" style=\"display: block; max-width: 100%; height: auto; border: 0; border-radius: 8px; margin: 12px 0;\" />"
                    ));
                    img_rest = &after_mid[close + 1..];
                    continue;
                }
            }
        }
        img_out.push_str("![");
        img_rest = after_open;
    }
    img_out.push_str(img_rest);
    s = img_out;

    // Inline links: [label](https://...)
    let mut out = String::new();
    let mut rest = s.as_str();
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        if let Some(mid) = after_open.find("](") {
            let label = &after_open[..mid];
            let after_mid = &after_open[mid + 2..];
            if let Some(close) = after_mid.find(')') {
                let url = after_mid[..close].trim();
                let safe_url = url.starts_with("https://")
                    || url.starts_with("http://")
                    || url.starts_with("mailto:");
                if safe_url {
                    out.push_str(&format!(
                        "<a href=\"{url}\" target=\"_blank\" rel=\"noopener\" style=\"color: #1A1AE8; text-decoration: underline;\">{label}</a>"
                    ));
                    rest = &after_mid[close + 1..];
                    continue;
                }
            }
        }
        out.push('[');
        rest = after_open;
    }
    out.push_str(rest);
    s = out;

    // Inline **bold**
    s = replace_delimited(&s, "**", "<strong style=\"color: #111111; font-weight: 700;\">", "</strong>");
    // Inline __underline__
    s = replace_delimited(&s, "__", "<u>", "</u>");
    // Inline ~~strikethrough~~
    s = replace_delimited(&s, "~~", "<s>", "</s>");
    // Inline *italic*
    s = replace_delimited(&s, "*", "<em>", "</em>");
    // Inline `code`
    s = replace_delimited(
        &s,
        "`",
        "<code style=\"font-family: 'JetBrains Mono', monospace; font-size: 13.5px; background: #f2f1f5; padding: 2px 6px; border-radius: 4px; color: #111111;\">",
        "</code>",
    );
    s
}

fn replace_delimited(input: &str, delim: &str, open_tag: &str, close_tag: &str) -> String {
    let mut result = String::new();
    let mut rest = input;
    while let Some(start) = rest.find(delim) {
        result.push_str(&rest[..start]);
        let after_start = &rest[start + delim.len()..];
        if let Some(end) = after_start.find(delim) {
            result.push_str(open_tag);
            result.push_str(&after_start[..end]);
            result.push_str(close_tag);
            rest = &after_start[end + delim.len()..];
        } else {
            result.push_str(delim);
            rest = after_start;
        }
    }
    result.push_str(rest);
    result
}

pub struct BrandedEmailOptions<'a> {
    pub title: &'a str,
    pub preheader: &'a str,
    pub badge_text: Option<&'a str>,
    pub hero_banner_url: Option<&'a str>,
    pub body_html: &'a str,
    pub recipient_email: &'a str,
    pub footer_note: &'a str,
}

/// Renders the canonical branded email shell (top pixelated bar, FZ logo header,
/// custom body, branded footer with `<!--email_off-->`, dynamic year, bottom bar).
pub fn render_branded_email(opts: BrandedEmailOptions<'_>) -> String {
    let year = Utc::now().year();
    let badge_html = match opts.badge_text.map(str::trim).filter(|s| !s.is_empty()) {
        Some(badge) => format!(
            r#"<td style="width: 14px; min-width: 10px; font-size: 0; line-height: 0;">&nbsp;</td>
<td align="right" style="vertical-align: middle; white-space: nowrap;">
  <span class="ack-pill-badge" style="display: inline-block; padding: 5px 13px; border-radius: 50px; background-color: #1A1AE8; font-family: 'JetBrains Mono', monospace; font-size: 11.5px; font-weight: 700; color: #FFF0E3; letter-spacing: 0.4px; white-space: nowrap;">{}</span>
</td>"#,
            escape_html(badge)
        ),
        None => String::new(),
    };

    let hero_html = match opts.hero_banner_url.map(str::trim).filter(|s| !s.is_empty()) {
        Some(url) => format!(
            r#"<div class="fullWidth" style="max-width: 552px; margin: 0 auto 20px auto;">
  <img src="{}" style="display: block; height: auto; border: 0; width: 100%; border-radius: 8px; box-shadow: 0 4px 20px rgba(0,0,0,0.12);" width="552" alt="" height="auto">
</div>"#,
            escape_html(url)
        ),
        None => String::new(),
    };

    format!(
        r#"<!doctype html>
<html xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" lang="en">
<head>
  <title>{title}</title>
  <meta http-equiv="Content-Type" content="text/html; charset=utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <style>
    * {{ box-sizing: border-box; }}
    body {{ margin: 0; padding: 0; }}
    a[x-apple-data-detectors] {{ color: inherit !important; text-decoration: inherit !important; }}
    @media (max-width: 620px) {{
      .row-content {{ width: 100% !important; }}
      .card-pad {{ padding-left: 20px !important; padding-right: 20px !important; }}
      .hdr-cell-pad {{ padding: 14px !important; }}
      .fz-logo-img {{ height: 27px !important; width: 51px !important; }}
      .brand-title-text {{ font-size: 15px !important; margin-left: 8px !important; }}
      .ack-pill-badge {{ font-size: 11px !important; padding: 4px 11px !important; }}
    }}
  </style>
</head>
<body style="margin: 0; padding: 0; -webkit-text-size-adjust: none; text-size-adjust: none; background-color: #f2f1f5;">
  <div style="display:none;max-height:0;overflow:hidden;mso-hide:all;">{preheader}</div>
  <table width="100%" border="0" cellpadding="0" cellspacing="0" role="presentation" style="background-color: #f2f1f5;">
    <tr>
      <td>
        <table class="row-content" align="center" border="0" cellpadding="0" cellspacing="0" role="presentation" style="background-color: #ffffff; color: #000000; width: 600px; margin: 0 auto;" width="600">
          <tr>
            <td style="width:100%;" align="center">
              <img src="https://faizal.uk/images/mail/pixelated-bar.png" style="display: block; height: auto; border: 0; width: 100%;" width="600" alt="">
            </td>
          </tr>
          <tr>
            <td class="hdr-cell-pad" style="width:100%; padding:16px 18px 12px 18px;" align="center">
              <table border="0" cellpadding="0" cellspacing="0" width="100%">
                <tr>
                  <td align="left" style="vertical-align: middle; white-space: nowrap;">
                    <a href="https://faizal.uk" target="_blank" rel="noopener" style="text-decoration: none; border: 0; display: inline-block; vertical-align: middle;">
                      <img src="https://faizal.uk/images/mail/fz_logo.png" class="fz-logo-img" height="28" width="53" alt="FZ" style="display: inline-block; vertical-align: middle; height: 28px; width: 53px; border: 0;" />
                    </a>
                    <span class="brand-title-text" style="font-family: 'Inter', Arial, sans-serif; font-size: 16px; font-weight: 800; letter-spacing: -0.2px; color: #111111; vertical-align: middle; margin-left: 10px; text-transform: uppercase; white-space: nowrap;">MOHAMMAD FAIZAL</span>
                  </td>
                  {badge_html}
                </tr>
              </table>
            </td>
          </tr>
          <tr>
            <td class="card-pad" style="padding: 12px 24px 28px 24px; font-family: 'Inter', Arial, sans-serif; text-align: left;">
              {hero_html}
              {body_html}
            </td>
          </tr>
          <tr>
            <td style="background-color: #faf9fb; border-top: 1px solid #e5e4e9; padding: 26px 20px 22px 20px; text-align: center;">
              <div style="margin-bottom: 12px;">
                <a href="https://faizal.uk" target="_blank" rel="noopener" style="text-decoration: none; border: 0; display: inline-block;">
                  <img src="https://faizal.uk/images/mail/fz_logo.png" height="28" width="53" alt="FZ" style="display: inline-block; height: 28px; width: 53px; border: 0;" />
                </a>
              </div>
              <p style="margin: 0; font-family: 'Inter', Arial, sans-serif; font-size: 12px; color: #716e7e; line-height: 1.6;">
                <!--email_off-->
                This email was sent to {recipient} · {footer_note}<br />
                © {year} Mohammad Faizal. All rights reserved.
                <!--/email_off-->
              </p>
            </td>
          </tr>
          <tr>
            <td style="width:100%; padding: 0;" align="center">
              <img src="https://faizal.uk/images/mail/pixelated-bar-bottom.png?v=3" style="display: block; height: auto; border: 0; width: 100%;" width="600" alt="">
            </td>
          </tr>
        </table>
      </td>
    </tr>
  </table>
</body>
</html>"#,
        title = escape_html(opts.title),
        preheader = escape_html(opts.preheader),
        badge_html = badge_html,
        hero_html = hero_html,
        body_html = opts.body_html,
        recipient = escape_html(opts.recipient_email),
        footer_note = escape_html(opts.footer_note),
        year = year,
    )
}

#[derive(Deserialize)]
pub struct ComposeAttachment {
    pub filename: String,
    pub content_type: Option<String>,
    pub content_base64: String,
    pub content_id: Option<String>,
}

#[derive(Deserialize)]
pub struct ComposeEmailRequest {
    pub to: Option<String>,
    pub cc: Option<String>,
    pub bcc: Option<String>,
    pub reply_to: Option<String>,
    pub subject: Option<String>,
    pub body: Option<String>,
    pub badge_text: Option<String>,
    pub show_badge: Option<bool>,
    pub hero_banner_url: Option<String>,
    pub show_hero: Option<bool>,
    pub footer_note: Option<String>,
    pub from_name: Option<String>,
    pub reply_to_message_id: Option<String>,
    pub attachments: Option<Vec<ComposeAttachment>>,
}

fn parse_email_list(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or("")
        .split(|c| c == ',' || c == ';')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty() && s.contains('@'))
        .collect()
}

/// POST /api/admin/mail/preview
pub async fn preview_composed_email(
    State(state): State<SharedState>,
    Json(payload): Json<ComposeEmailRequest>,
) -> impl IntoResponse {
    let ar = load_auto_responder_config(&state.db).await;
    let recipient = payload
        .to
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("preview@example.com");
    let subject = payload
        .subject
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Message from Mohammad Faizal");
    let raw_body = payload.body.as_deref().unwrap_or("");
    let mut body_html = markdown_to_email_html(raw_body);
    // In live preview, swap cid:<id> references with inline data URLs so pasted images display immediately.
    if let Some(ref atts) = payload.attachments {
        for att in atts {
            if let Some(ref cid) = att.content_id.as_deref().filter(|s| !s.trim().is_empty()) {
                let data_url = if att.content_base64.starts_with("data:") {
                    att.content_base64.clone()
                } else {
                    let ct = att.content_type.as_deref().unwrap_or("image/png");
                    format!("data:{ct};base64,{}", att.content_base64.trim())
                };
                body_html = body_html.replace(&format!("cid:{cid}"), &data_url);
            }
        }
    }
    let badge = if payload.show_badge.unwrap_or(false) {
        payload.badge_text.as_deref()
    } else {
        None
    };
    let hero = if payload.show_hero.unwrap_or(false) {
        payload
            .hero_banner_url
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or(Some(ar.hero_banner_url.as_str()))
    } else {
        None
    };
    let footer_note = payload
        .footer_note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(ar.footer_note.as_str());

    let preheader = raw_body.lines().next().unwrap_or(subject);
    let html = render_branded_email(BrandedEmailOptions {
        title: subject,
        preheader,
        badge_text: badge,
        hero_banner_url: hero,
        body_html: &body_html,
        recipient_email: recipient,
        footer_note,
    });

    Json(serde_json::json!({ "success": true, "html": html }))
}

/// POST /api/admin/mail/send
pub async fn send_composed_email(
    State(state): State<SharedState>,
    Json(payload): Json<ComposeEmailRequest>,
) -> impl IntoResponse {
    let to_list = parse_email_list(payload.to.as_deref());
    let cc_list = parse_email_list(payload.cc.as_deref());
    let bcc_list = parse_email_list(payload.bcc.as_deref());
    let subject = payload.subject.as_deref().unwrap_or("").trim().to_string();
    let raw_body = payload.body.as_deref().unwrap_or("").trim().to_string();

    if to_list.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": "At least one valid To email is required." })),
        );
    }
    let primary_to = to_list[0].clone();
    if subject.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": "Subject is required." })),
        );
    }
    if raw_body.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "success": false, "error": "Email body cannot be empty." })),
        );
    }

    let ar = load_auto_responder_config(&state.db).await;
    let body_html = markdown_to_email_html(&raw_body);
    let badge = if payload.show_badge.unwrap_or(false) {
        payload.badge_text.as_deref()
    } else {
        None
    };
    let hero = if payload.show_hero.unwrap_or(false) {
        payload
            .hero_banner_url
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or(Some(ar.hero_banner_url.as_str()))
    } else {
        None
    };
    let footer_note = payload
        .footer_note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(ar.footer_note.as_str());
    let from_name = payload
        .from_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Mohammad Faizal");

    let reply_to = payload
        .reply_to
        .as_deref()
        .map(str::trim)
        .filter(|s| s.contains('@'))
        .unwrap_or(&ar.reply_to);

    let html = render_branded_email(BrandedEmailOptions {
        title: &subject,
        preheader: raw_body.lines().next().unwrap_or(&subject),
        badge_text: badge,
        hero_banner_url: hero,
        body_html: &body_html,
        recipient_email: &primary_to,
        footer_note,
    });
    let text = format!(
        "{raw_body}\n\n---\nThis email was sent to {primary_to} · {footer_note}\n© {} Mohammad Faizal. All rights reserved.",
        Utc::now().year()
    );

    let raw_attachments = payload.attachments.unwrap_or_default();
    if raw_attachments.len() > MAX_ATTACHMENTS {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "success": false,
                "error": format!("Maximum {MAX_ATTACHMENTS} attachments allowed.")
            })),
        );
    }

    let mut attachments: Vec<EmailAttachment> = Vec::with_capacity(raw_attachments.len());
    let mut total_bytes: usize = 0;
    for att in raw_attachments {
        let filename = att.filename.trim().replace(['/', '\\'], "_");
        if filename.is_empty() {
            continue;
        }
        let b64_clean = att
            .content_base64
            .split_once(',')
            .map(|(_, rest)| rest)
            .unwrap_or(&att.content_base64)
            .trim();
        let data = match B64.decode(b64_clean) {
            Ok(bytes) => bytes,
            Err(_) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({
                        "success": false,
                        "error": format!("Invalid attachment encoding for '{filename}'.")
                    })),
                );
            }
        };
        total_bytes = total_bytes.saturating_add(data.len());
        if total_bytes > MAX_TOTAL_ATTACHMENT_BYTES {
            return (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(serde_json::json!({
                    "success": false,
                    "error": "Total attachment size exceeds 10 MB limit."
                })),
            );
        }
        attachments.push(EmailAttachment {
            filename,
            content_type: att
                .content_type
                .unwrap_or_else(|| "application/octet-stream".into()),
            data,
            content_id: att
                .content_id
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
        });
    }

    info!(
        "Admin: sending branded email to {:?} (cc={}, bcc={}, subject='{}', attachments={})",
        to_list,
        cc_list.len(),
        bcc_list.len(),
        subject,
        attachments.len()
    );

    match send_custom_email(
        &to_list,
        &cc_list,
        &bcc_list,
        from_name,
        &ar.from_email,
        reply_to,
        payload.reply_to_message_id.as_deref(),
        &subject,
        &html,
        &text,
        &attachments,
    )
    .await
    {
        Ok(()) => {
            for addr in to_list.iter().chain(cc_list.iter()).chain(bcc_list.iter()) {
                record_incoming_contact(&state.db, addr, "", &subject).await;
            }
            let _ = crate::db::log_mail_responder_event(
                &state.db,
                payload.reply_to_message_id.as_deref().unwrap_or(""),
                &to_list.join(", "),
                &subject,
                "MANUAL_SENT",
            )
            .await;
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "success": true,
                    "message": format!("Sent to {}.", to_list.join(", "))
                })),
            )
        }
        Err(e) => {
            error!("Admin manual email send failed for {:?}: {}", to_list, e);
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "success": false, "error": e })),
            )
        }
    }
}

/// GET /api/admin/mail/signature
pub async fn get_gmail_signature() -> impl IntoResponse {
    let html = r#"<table cellpadding="0" cellspacing="0" border="0" style="font-family:Inter,Arial,sans-serif;font-size:13px;color:#222;">
  <tr>
    <td style="padding-right:12px;vertical-align:middle;">
      <a href="https://faizal.uk" target="_blank" rel="noopener" style="text-decoration:none;border:0;">
        <img src="https://faizal.uk/images/mail/fz_logo.png" width="44" height="23" alt="FZ" style="display:block;border:0;width:44px;height:23px;" />
      </a>
    </td>
    <td style="border-left:2px solid #1A1AE8;padding-left:12px;vertical-align:middle;line-height:1.4;">
      <strong style="color:#111;font-size:13.5px;">Mohammad Faizal</strong><br />
      <span style="color:#666;font-size:12px;">me@faizal.uk</span>
    </td>
  </tr>
</table>"#;
    Json(serde_json::json!({ "success": true, "html": html }))
}

#[cfg(test)]
mod tests {
    use super::{markdown_to_email_html, render_branded_email, BrandedEmailOptions};

    #[test]
    fn markdown_escapes_html_and_renders_formatting() {
        let out = markdown_to_email_html("Hello **world** and <script>x</script>\n\n- item one\n- [link](https://faizal.uk)");
        assert!(out.contains("<strong"));
        assert!(out.contains("&lt;script&gt;"));
        assert!(!out.contains("<script>"));
        assert!(out.contains("<li"));
        assert!(out.contains("href=\"https://faizal.uk\""));
    }

    #[test]
    fn branded_shell_hides_badge_and_hero_when_omitted() {
        let html = render_branded_email(BrandedEmailOptions {
            title: "Hello",
            preheader: "Hi",
            badge_text: None,
            hero_banner_url: None,
            body_html: "<p>Custom body</p>",
            recipient_email: "friend@example.com",
            footer_note: "Made with love & curiosity 🤍",
        });
        assert!(html.contains("Custom body"));
        assert!(html.contains("This email was sent to friend@example.com"));
        assert!(html.contains("<!--email_off-->"));
        assert!(!html.contains("<span class=\"ack-pill-badge\""));
        assert!(!html.contains("hero_aurora_v2"));
    }
}
