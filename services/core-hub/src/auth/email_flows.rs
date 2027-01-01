use crate::config::AppConfig;
use crate::db::DbPool;
use crate::mailer;

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn render_auth_email(title: &str, content: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{}</title></head>
<body style="margin:0;padding:24px 12px;background:#090b0d;color:#eef2f4;font-family:Arial,Helvetica,sans-serif;">
  <table role="presentation" width="100%" cellspacing="0" cellpadding="0" style="max-width:560px;margin:0 auto;background:#121619;border:1px solid #293137;border-radius:8px;">
    <tr><td style="padding:24px 28px 0;"><img src="https://faizal.uk/images/mail/fz_logo_hq.png" width="56" height="30" alt="FZ monogram" style="display:block;width:56px;height:30px;"></td></tr>
    <tr><td style="padding:10px 28px 0;color:#a8ff35;font-size:13px;font-weight:bold;letter-spacing:1px;">NEXUS AUTH</td></tr>
    <tr><td style="padding:18px 28px 4px;"><h1 style="margin:0;color:#f5f7f8;font-size:22px;line-height:1.35;">{}</h1></td></tr>
    <tr><td style="padding:8px 28px 28px;color:#c0c8cc;font-size:15px;line-height:1.65;">{}</td></tr>
    <tr><td style="padding:16px 28px;border-top:1px solid #293137;color:#89949a;font-size:12px;line-height:1.5;">Nexus Central Auth · <a href="https://faizal.uk" style="color:#a8ff35;text-decoration:none;">faizal.uk</a></td></tr>
  </table>
</body>
</html>"#,
        escape_html(title),
        escape_html(title),
        content
    )
}

pub fn render_otp_email(otp_code: &str, product_name: &str) -> String {
    let safe_code = escape_html(otp_code);
    let safe_product_name = escape_html(product_name);
    let content = format!(
        "<p>Use this six-digit code to sign in to <strong>{}</strong>. It expires in <strong>10 minutes</strong>.</p><p style=\"margin:24px 0;padding:18px;background:#1a2226;border:1px solid #a8ff35;border-radius:6px;color:#a8ff35;font-family:monospace;font-size:32px;font-weight:bold;letter-spacing:8px;text-align:center;\">{}</p><p>If you did not request this code, you can ignore this message.</p>",
        safe_product_name,
        safe_code,
    );
    render_auth_email(&format!("{} sign-in code", product_name), &content)
}

pub fn render_magic_link_email(verify_url: &str, product_name: &str) -> String {
    let safe_url = escape_html(verify_url);
    let safe_product_name = escape_html(product_name);
    let content = format!(
        "<p>Use the link below to sign in to your Nexus account for <strong>{}</strong>. It expires in <strong>15 minutes</strong> and can only be used once.</p><p style=\"margin:24px 0;\"><a href=\"{}\" style=\"display:inline-block;padding:13px 20px;background:#a8ff35;border-radius:6px;color:#10140c;font-weight:bold;text-decoration:none;\">Sign in</a></p><p style=\"font-size:13px;word-break:break-all;\">If the button does not work, open this link:<br><a href=\"{}\" style=\"color:#a8ff35;\">{}</a></p>",
        safe_product_name,
        safe_url,
        safe_url,
        safe_url
    );
    render_auth_email(&format!("Sign in to {}", product_name), &content)
}

pub fn render_password_reset_email(
    reset_url: &str,
    magic_login_url: &str,
    product_name: &str,
) -> String {
    let safe_reset_url = escape_html(reset_url);
    let safe_magic_url = escape_html(magic_login_url);
    let safe_product_name = escape_html(product_name);
    let content = format!(
        "<p>Choose an option to get back into your Nexus account for <strong>{}</strong>. The sign-in link expires in <strong>15 minutes</strong>; the password reset link expires in <strong>1 hour</strong>.</p><p style=\"margin:20px 0 12px;\"><a href=\"{}\" style=\"display:inline-block;padding:13px 20px;background:#a8ff35;border-radius:6px;color:#10140c;font-weight:bold;text-decoration:none;\">Sign in without a password</a></p><p style=\"margin:12px 0 20px;\"><a href=\"{}\" style=\"color:#a8ff35;\">Reset your password</a></p><p style=\"font-size:13px;word-break:break-all;\">Sign-in link: {}<br>Password reset link: {}</p>",
        safe_product_name,
        safe_magic_url,
        safe_reset_url,
        safe_magic_url,
        safe_reset_url
    );
    render_auth_email(
        &format!("Sign in or reset your {} password", product_name),
        &content,
    )
}

pub fn render_login_alert_email(
    name: &str,
    device_name: &str,
    product_name: &str,
    login_time: &str,
) -> String {
    let content = format!(
        "<p>Hello {}, a successful sign-in was detected for your Nexus account.</p><table role=\"presentation\" cellspacing=\"0\" cellpadding=\"0\" style=\"width:100%;margin:20px 0;border-collapse:collapse;\"><tr><td style=\"padding:10px 0;border-bottom:1px solid #293137;color:#89949a;\">Device / browser</td><td style=\"padding:10px 0;border-bottom:1px solid #293137;color:#f5f7f8;text-align:right;\">{}</td></tr><tr><td style=\"padding:10px 0;border-bottom:1px solid #293137;color:#89949a;\">App / website</td><td style=\"padding:10px 0;border-bottom:1px solid #293137;color:#f5f7f8;text-align:right;\">{}</td></tr><tr><td style=\"padding:10px 0;color:#89949a;\">Time</td><td style=\"padding:10px 0;color:#f5f7f8;text-align:right;\">{}</td></tr></table><p>If this wasn't you, change your password and review your active sessions.</p>",
        escape_html(name),
        escape_html(device_name),
        escape_html(product_name),
        escape_html(login_time)
    );
    render_auth_email("New sign-in to your account", &content)
}

pub async fn send_login_alert_email(
    config: &AppConfig,
    db: &DbPool,
    recipient: &str,
    name: &str,
    device_name: &str,
    product_name: &str,
    login_time: &str,
) -> Result<(), String> {
    let subject = "New sign-in to your Nexus account";
    let html = render_login_alert_email(name, device_name, product_name, login_time);
    let text = format!(
        "Hello {}, a successful Nexus sign-in was detected.\nDevice / browser: {}\nApp / website: {}\nTime: {}\n\nIf this wasn't you, change your password and review your active sessions.",
        name, device_name, product_name, login_time
    );
    mailer::send_auth_email_with_text(
        config,
        db,
        recipient,
        subject,
        html,
        text,
        "auth_login_alert",
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::{
        render_login_alert_email, render_magic_link_email, render_otp_email,
        render_password_reset_email,
    };

    #[test]
    fn auth_emails_share_branding_and_escape_dynamic_content() {
        let alert = render_login_alert_email(
            "<User>",
            "Chrome on Windows",
            "<Nexus Admin>",
            "2026-12-12 10:00 UTC",
        );
        let otp = render_otp_email("123456", "<Nexus Account>");
        let magic_link =
            render_magic_link_email("https://faizal.uk/auth?token=abc&next=x", "<Faizal.uk>");
        let reset = render_password_reset_email(
            "https://faizal.uk/reset?token=reset",
            "https://faizal.uk/verify?token=magic",
            "<Nexus Account>",
        );

        assert!(alert.contains("&lt;User&gt;"));
        assert!(alert.contains("&lt;Nexus Admin&gt;"));
        assert!(alert.contains("Device / browser"));
        assert!(alert.contains("App / website"));
        assert!(otp.contains("NEXUS AUTH"));
        assert!(otp.contains("#a8ff35"));
        assert!(otp.contains("&lt;Nexus Account&gt;"));
        assert!(otp.contains("<title>&lt;Nexus Account&gt; sign-in code</title>"));
        assert!(magic_link.contains("token=abc&amp;next=x"));
        assert!(magic_link.contains("&lt;Faizal.uk&gt;"));
        assert!(magic_link.contains("NEXUS AUTH"));
        assert!(reset.contains("&lt;Nexus Account&gt;"));
        assert!(reset.contains("<title>Sign in or reset your &lt;Nexus Account&gt; password</title>"));
    }
}

pub async fn send_otp_email(
    config: &AppConfig,
    db: &DbPool,
    recipient: &str,
    code: &str,
    product_name: &str,
) -> Result<(), String> {
    let subject = format!("{} verification code: {}", product_name, code);
    let html = render_otp_email(code, product_name);
    let text = format!(
        "Your {} verification code is: {}\n\n{}\n\nThis one-time code expires in 10 minutes. If you did not request it, ignore this message.\n\n@faizal.uk #{}",
        product_name, code, code, code
    );
    mailer::send_auth_email_with_text(config, db, recipient, &subject, html, text, "auth_otp").await
}

pub async fn send_magic_link_email(
    config: &AppConfig,
    db: &DbPool,
    recipient: &str,
    verify_url: &str,
    product_name: &str,
) -> Result<(), String> {
    let subject = format!("Sign in to {} (magic link)", product_name);
    let html = render_magic_link_email(verify_url, product_name);
    let text = format!(
        "Use this single-use link to sign in to {} within 15 minutes:\n{}",
        product_name, verify_url
    );
    mailer::send_auth_email_with_text(
        config,
        db,
        recipient,
        &subject,
        html,
        text,
        "auth_magic_link",
    )
    .await
}

pub async fn send_reset_password_email(
    config: &AppConfig,
    db: &DbPool,
    recipient: &str,
    reset_url: &str,
    magic_login_url: &str,
    product_name: &str,
) -> Result<(), String> {
    let subject = format!("Sign in or reset your {} password", product_name);
    let html = render_password_reset_email(reset_url, magic_login_url, product_name);
    let text = format!(
        "Sign in to {} without a password (15-minute link): {}\nReset your password (1-hour link): {}",
        product_name, magic_login_url, reset_url
    );
    mailer::send_auth_email_with_text(
        config,
        db,
        recipient,
        &subject,
        html,
        text,
        "auth_password_reset",
    )
    .await
}
