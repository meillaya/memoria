//! Best-effort desktop notifications for insertion policy copies. The
//! notification contains only a fixed message, never the transcript.

use std::time::Duration;

use zbus::zvariant::OwnedVariant;

/// Shows `message` from Memoria. A missing notification service is ignored;
/// the dictation has already landed on the clipboard.
pub(crate) fn send(message: &str) {
    let message = message.to_owned();
    let _ = std::thread::Builder::new()
        .name("memoria-notify".into())
        .spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            runtime.block_on(async move {
                let _ = tokio::time::timeout(Duration::from_millis(800), async move {
                    let connection = zbus::Connection::session().await?;
                    let hints = std::collections::HashMap::<String, OwnedVariant>::new();
                    let actions: Vec<&str> = Vec::new();
                    let body = (
                        "Memoria",
                        0u32,
                        "dialog-information",
                        "Memoria",
                        message.as_str(),
                        actions,
                        hints,
                        2500i32,
                    );
                    let _ = connection
                        .call_method(
                            Some("org.freedesktop.Notifications"),
                            "/org/freedesktop/Notifications",
                            Some("org.freedesktop.Notifications"),
                            "Notify",
                            &body,
                        )
                        .await?;
                    Ok::<(), zbus::Error>(())
                })
                .await;
            });
        });
}
