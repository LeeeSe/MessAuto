pub mod actor;
pub mod commands;
pub mod email;
pub mod message;
pub mod watcher;

use crate::config::Config;
use actor::MonitorActor;
use commands::MonitorCommand;
use rust_i18n::t;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

pub fn start_monitoring_actor(config: Arc<Mutex<Config>>) -> mpsc::Sender<MonitorCommand> {
    let (sender, receiver) = mpsc::channel(32);
    let mut actor = MonitorActor::new(receiver, config.clone());
    let sender_clone = sender.clone();

    tokio::spawn(async move {
        // Scope the lock so it is not held across actor.run().await.
        let (listen_message, listen_email) = {
            let config = config.lock().unwrap();
            (config.listen_message, config.listen_email)
        };
        if listen_message {
            if let Err(e) = sender_clone
                .send(MonitorCommand::StartMessageMonitoring)
                .await
            {
                log::error!("{}", t!("actor.failed_to_send_initial_start_message", error = e));
            }
        }
        if listen_email {
            if let Err(e) = sender_clone
                .send(MonitorCommand::StartEmailMonitoring)
                .await
            {
                log::error!("{}", t!("actor.failed_to_send_initial_start_email", error = e));
            }
        }

        actor.run().await;
    });

    sender
}
