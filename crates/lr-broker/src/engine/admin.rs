use super::conn::Command;
use super::{site_of, Engine};
use crate::policy::{Applied, PolicyError};
use lr_abstractions::{Level, ReserveRow};
use lr_proto::BrokerToRunner;
use tokio::sync::{mpsc, oneshot};

pub(crate) enum AdminCommand {
    Reload {
        text: String,
        reply: oneshot::Sender<Result<Applied, PolicyError>>,
    },
    Revoked {
        name: String,
        reply: oneshot::Sender<()>,
    },
    ReserveTake {
        row: ReserveRow,
        ttl_s: u64,
        reply: oneshot::Sender<Result<(), String>>,
    },
    ReserveRelease {
        name: String,
        reply: oneshot::Sender<Result<bool, String>>,
    },
    ReserveList {
        reply: oneshot::Sender<Vec<ReserveRow>>,
    },
}

/// Administrative access to a running broker for the assembly's local admin channel
/// (spec 3.9: `policy reload`, `runner remove`, `client remove` exist on local IPC only).
#[derive(Clone)]
pub struct BrokerHandle(pub(crate) mpsc::Sender<Command>);

impl BrokerHandle {
    /// `policy reload`: checks and applies `text`; an invalid file keeps the running policy.
    /// When `[grace]` changed, every connected runner gets `settings_update`.
    pub async fn reload_policy(&self, text: &str) -> Result<Applied, PolicyError> {
        let (reply, rx) = oneshot::channel();
        let cmd = Command::Admin(AdminCommand::Reload {
            text: text.to_string(),
            reply,
        });
        let stopped = || PolicyError::at("broker", None, None, "the broker is not running".into());
        self.0.send(cmd).await.map_err(|_| stopped())?;
        rx.await.map_err(|_| stopped())?
    }

    /// The key of machine `name` was revoked: its live connections are closed at once, and a
    /// job running on one of its runners is `lost` with `runner_removed` right away, its
    /// resources back in the pool (spec 3.9); waiting orders of other clients stay queued for
    /// other runners. For a client (hub) key its waiting orders are cancelled with
    /// `client_removed`, its running orders follow `[orphans] running`, and its result outbox
    /// is deleted (spec 15.5).
    pub async fn revoked(&self, name: &str) {
        let (reply, rx) = oneshot::channel();
        let cmd = Command::Admin(AdminCommand::Revoked {
            name: name.to_string(),
            reply,
        });
        if self.0.send(cmd).await.is_ok() {
            let _ = rx.await;
        }
    }
}

impl BrokerHandle {
    /// Holds memory, cores and tags of the pool for load outside the broker; the same name
    /// replaces its earlier reservation. It starts now, on the broker clock (the times of `row`
    /// are overwritten), and lapses after `ttl_s` seconds unless released.
    pub async fn reserve_take(&self, row: ReserveRow, ttl_s: u64) -> Result<(), String> {
        let (reply, rx) = oneshot::channel();
        let cmd = Command::Admin(AdminCommand::ReserveTake { row, ttl_s, reply });
        let stopped = || "the broker is not running".to_string();
        self.0.send(cmd).await.map_err(|_| stopped())?;
        rx.await.map_err(|_| stopped())?
    }

    /// Releases the reservation `name`; `false` when there was none.
    pub async fn reserve_release(&self, name: &str) -> Result<bool, String> {
        let (reply, rx) = oneshot::channel();
        let cmd = Command::Admin(AdminCommand::ReserveRelease {
            name: name.to_string(),
            reply,
        });
        let stopped = || "the broker is not running".to_string();
        self.0.send(cmd).await.map_err(|_| stopped())?;
        rx.await.map_err(|_| stopped())?
    }

    /// The reservations held now, by name.
    pub async fn reserve_list(&self) -> Result<Vec<ReserveRow>, String> {
        let (reply, rx) = oneshot::channel();
        let cmd = Command::Admin(AdminCommand::ReserveList { reply });
        let stopped = || "the broker is not running".to_string();
        self.0.send(cmd).await.map_err(|_| stopped())?;
        rx.await.map_err(|_| stopped())
    }
}

impl Engine {
    pub(crate) async fn admin(&mut self, cmd: AdminCommand) {
        match cmd {
            AdminCommand::Reload { text, reply } => {
                let result = self.policy.reload(&text);
                self.count_reload(result.is_ok());
                if let Ok(applied) = &result {
                    self.site = site_of(self.policy.file());
                    if let Some(update) = &applied.settings_update {
                        let conns: Vec<_> = self.runners.values().filter_map(|r| r.conn).collect();
                        for conn in conns {
                            self.send(conn, &BrokerToRunner::SettingsUpdate(update.clone()));
                        }
                    }
                    self.diag(Level::Info, "policy reloaded", &[]);
                }
                let _ = reply.send(result);
                self.plan().await;
            }
            AdminCommand::Revoked { name, reply } => {
                self.revoke(&name).await;
                let _ = reply.send(());
                self.plan().await;
            }
            AdminCommand::ReserveTake { row, ttl_s, reply } => {
                let _ = reply.send(self.reserve_take(row, ttl_s).await);
            }
            AdminCommand::ReserveRelease { name, reply } => {
                let _ = reply.send(self.reserve_release(&name).await);
            }
            AdminCommand::ReserveList { reply } => {
                let _ = reply.send(self.reserves.values().cloned().collect());
            }
        }
    }
}
