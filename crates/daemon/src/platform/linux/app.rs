//! Closing the desktop app over the session bus (D80): its `GApplication` "quit" action, which
//! closes the window as the window's own close button does. It never starts the app.

use std::collections::HashMap;
use std::time::Duration;

use tokio::runtime::Handle;
use zbus::Connection;
use zbus::proxy::{Builder, CacheProperties, MethodFlags};
use zbus::zvariant::Value;

use crate::platform::AppCloser;

/// `APPLICATION_ID` in `app/linux/CMakeLists.txt`: the app's bus name.
const APP_ID: &str = "io.github.danielesc0911.lemusync";
const APP_PATH: &str = "/io/github/danielesc0911/lemusync";
const TIMEOUT: Duration = Duration::from_secs(2);

struct LinuxAppCloser {
    rt: Handle,
}

impl AppCloser for LinuxAppCloser {
    fn close_app(&self) {
        self.rt.spawn(async {
            let call = async { close(&Connection::session().await?, APP_ID).await };
            match tokio::time::timeout(TIMEOUT, call).await {
                Ok(Ok(true)) => {}
                Ok(Ok(false)) => tracing::debug!("close app: the app is not running"),
                Ok(Err(e)) => tracing::warn!("close app failed: {e}"),
                Err(_) => tracing::warn!("close app: no answer within {TIMEOUT:?}"),
            }
        });
    }
}

/// Activates "quit" on the application that owns `name`; `false` when nothing owns it.
async fn close(conn: &Connection, name: &str) -> zbus::Result<bool> {
    let app: zbus::Proxy<'_> = Builder::new(conn)
        .destination(name)?
        .path(APP_PATH)?
        .interface("org.freedesktop.Application")?
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    let body = (
        "quit",
        Vec::<Value<'_>>::new(),
        HashMap::<&str, Value<'_>>::new(),
    );
    let reply: zbus::Result<Option<()>> = app
        .call_with_flags("ActivateAction", MethodFlags::NoAutoStart.into(), &body)
        .await;
    match reply {
        Ok(_) => Ok(true),
        Err(zbus::Error::MethodError(e, _, _))
            if matches!(
                e.as_str(),
                "org.freedesktop.DBus.Error.ServiceUnknown"
                    | "org.freedesktop.DBus.Error.NameHasNoOwner"
            ) =>
        {
            Ok(false)
        }
        Err(e) => Err(e),
    }
}

/// Start the app closer. Must be called inside a tokio runtime.
#[must_use]
pub fn start_app_closer() -> Box<dyn AppCloser> {
    Box::new(LinuxAppCloser {
        rt: Handle::current(),
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::{Arc, Mutex, PoisonError};

    use zbus::message::{Flags, Header};
    use zbus::zvariant::OwnedValue;

    use super::*;

    /// `(action, parameters, the call had NoAutoStart)`.
    type Calls = Arc<Mutex<Vec<(String, usize, bool)>>>;

    struct FakeApp {
        calls: Calls,
    }

    // The interface macro needs owned arguments.
    #[allow(clippy::needless_pass_by_value)]
    #[zbus::interface(name = "org.freedesktop.Application")]
    impl FakeApp {
        fn activate_action(
            &self,
            action: String,
            parameter: Vec<OwnedValue>,
            platform_data: HashMap<String, OwnedValue>,
            #[zbus(header)] header: Header<'_>,
        ) {
            drop(platform_data);
            let no_start = header.primary().flags().contains(Flags::NoAutoStart);
            self.calls
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((action, parameter.len(), no_start));
        }
    }

    #[test]
    fn the_bus_name_is_the_apps_application_id() {
        let cmake = include_str!("../../../../../app/linux/CMakeLists.txt");
        assert!(cmake.contains(&format!("set(APPLICATION_ID \"{APP_ID}\")")));
        assert_eq!(APP_PATH, format!("/{}", APP_ID.replace('.', "/")));
    }

    // A name of its own, so a run on the wrong bus can't reach the real app.
    #[tokio::test]
    #[ignore = "throwaway bus only: dbus-run-session -- cargo test -p lemusync-daemon --lib platform::linux::app -- --ignored"]
    async fn quit_reaches_a_running_app_and_a_missing_one_is_normal() {
        const NAME: &str = "io.github.danielesc0911.lemusync.Test";
        let conn = Connection::session().await.unwrap();
        assert!(!close(&conn, NAME).await.unwrap(), "nothing owns the name");
        let calls = Calls::default();
        let app = FakeApp {
            calls: Arc::clone(&calls),
        };
        let _service = zbus::connection::Builder::session()
            .unwrap()
            .name(NAME)
            .unwrap()
            .serve_at(APP_PATH, app)
            .unwrap()
            .build()
            .await
            .unwrap();
        assert!(close(&conn, NAME).await.unwrap());
        assert_eq!(
            *calls.lock().unwrap_or_else(PoisonError::into_inner),
            [("quit".to_owned(), 0, true)]
        );
    }
}
