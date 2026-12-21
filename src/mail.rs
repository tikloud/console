use std::path::PathBuf;

use async_trait::async_trait;

use crate::util::random_hex;

#[derive(Debug, Clone, thiserror::Error)]
#[error("email delivery failed: {0}")]
pub struct MailError(pub &'static str);

#[async_trait]
pub trait EmailSender: Send + Sync {
    async fn send_verification(
        &self,
        to: &str,
        display_name: &str,
        verification_link: &str,
    ) -> Result<(), MailError>;
}

/// Development sender: writes the message to a local file so the verification
/// link is not printed to logs. Swap for an SMTP/provider implementation later.
pub struct DevFileEmailSender {
    outbox: PathBuf,
}

impl DevFileEmailSender {
    pub fn new(outbox: impl Into<PathBuf>) -> Self {
        Self {
            outbox: outbox.into(),
        }
    }
}

fn header_safe(value: &str) -> String {
    value.replace(['\r', '\n'], " ")
}

#[async_trait]
impl EmailSender for DevFileEmailSender {
    async fn send_verification(
        &self,
        to: &str,
        display_name: &str,
        verification_link: &str,
    ) -> Result<(), MailError> {
        tokio::fs::create_dir_all(&self.outbox)
            .await
            .map_err(|_| MailError("create_outbox"))?;
        let name = format!("{}-{}.eml", chrono::Utc::now().timestamp(), random_hex(6));
        let message = format!(
            "To: {}\r\nSubject: Verify your Ti Kloud email\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nHello {},\r\n\r\nVerify your email address to continue creating your Ti Kloud domain:\r\n{}\r\n\r\nThis link expires in 24 hours. If you did not request it, ignore this message.\r\n",
            header_safe(to),
            header_safe(display_name),
            verification_link
        );
        tokio::fs::write(self.outbox.join(name), message)
            .await
            .map_err(|_| MailError("write_outbox"))?;
        Ok(())
    }
}
