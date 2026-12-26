use crate::{
    host_plugin::HostPlugin,
    interface::{Feature, Interface},
};
use std::{collections::HashMap, error::Error, marker::PhantomData, sync::Arc};
use tokio::{
    sync::{mpsc, oneshot},
    task::JoinError,
};

pub type Job = Box<dyn FnOnce(&mut HostPlugin) + Send + 'static>;

#[derive(Debug)]
pub enum HostCallError {
    MissingFeature,
    WorkerStopped,
    ReplyDropped,
    UnknownPlugin,
    DispatchTaskFailed(JoinError),
}

impl std::fmt::Display for HostCallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Error during plugin call: {:?}", self)
    }
}

impl Error for HostCallError {}

pub struct PluginHostInterface<F: Feature> {
    senders: Arc<HashMap<String, mpsc::Sender<Job>>>,
    feature: PhantomData<fn() -> F>,
}

impl<F: Feature> PluginHostInterface<F> {
    pub fn create(feature_map: Arc<HashMap<String, mpsc::Sender<Job>>>) -> Self {
        Self {
            senders: feature_map,
            feature: PhantomData,
        }
    }

    pub async fn call_sender<R, C>(sender: mpsc::Sender<Job>, call: C) -> Result<R, HostCallError>
    where
        R: Send + 'static,
        C: for<'a> FnOnce(Interface<'a, F>) -> R + Send + 'static,
    {
        let (tx, rx) = oneshot::channel();

        let job: Job = Box::new(move |plugin| {
            let result = match plugin.interface::<F>() {
                Some(interface) => Ok(call(interface)),
                None => Err(HostCallError::MissingFeature),
            };
            let _ = tx.send(result);
        });

        sender
            .send(job)
            .await
            .map_err(|_| HostCallError::WorkerStopped)?;
        rx.await.map_err(|_| HostCallError::ReplyDropped)?
    }

    pub async fn call_one<R, C>(&self, plugin_id: &str, call: C) -> Result<R, HostCallError>
    where
        R: Send + 'static,
        C: for<'a> FnOnce(Interface<'a, F>) -> R + Send + 'static,
    {
        let sender = self
            .senders
            .get(plugin_id)
            .ok_or(HostCallError::UnknownPlugin)?
            .clone();

        Self::call_sender(sender, call).await
    }

    pub async fn call_all<R, C>(&self, call: C) -> Vec<(String, Result<R, HostCallError>)>
    where
        R: Send + 'static,
        C: for<'a> FnOnce(Interface<'a, F>) -> R + Clone + Send + 'static,
    {
        let mut pending = Vec::with_capacity(self.senders.len());

        for (id, sender) in self.senders.iter() {
            let sender = sender.clone();
            let call = call.clone();
            let task = tokio::spawn(async move { Self::call_sender(sender, call).await });
            pending.push((id.clone(), task));
        }

        let mut results = Vec::with_capacity(pending.len());
        for (id, task) in pending {
            let result = match task.await {
                Ok(result) => result,
                Err(error) => Err(HostCallError::DispatchTaskFailed(error)),
            };
            results.push((id, result));
        }
        results
    }

    /// Gets amount of available feature plugins count
    pub fn get_feature_plugin_count(&self) -> usize {
        self.senders.len()
    }
}
