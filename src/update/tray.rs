use super::{EVERY, RETRY, VERSION, check, install};
use anyhow::Result;
use squiggle_core::update::{Release, follows_releases};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Instant;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    Checking,
    Current,
    CheckFailed,
    Available(Arc<Release>),
    Installing,
    InstallFailed(Arc<Release>),
    Installed,
}

pub struct Updater {
    status: Status,
    job: Option<JoinHandle<Status>>,
    next: Instant,
}

impl Updater {
    pub fn start() -> Option<Self> {
        follows_releases(VERSION).then(Self::new)
    }

    fn new() -> Self {
        Self {
            status: Status::Idle,
            job: None,
            next: Instant::now(),
        }
    }

    pub fn status(&self) -> Status {
        self.status.clone()
    }

    pub fn check_now(&mut self) {
        self.begin_check(true, check);
    }

    fn begin_check(
        &mut self,
        manual: bool,
        fetch: impl FnOnce() -> Result<Option<Release>> + Send + 'static,
    ) {
        if self.job.is_some() || self.status == Status::Installed {
            return;
        }
        self.status = Status::Checking;
        self.job = Some(thread::spawn(move || match fetch() {
            Ok(Some(release)) => Status::Available(Arc::new(release)),
            Ok(None) if manual => Status::Current,
            Ok(None) => Status::Idle,
            Err(err) => {
                note!("update check: {err:#}");
                Status::CheckFailed
            }
        }));
    }

    pub fn install(&mut self) {
        self.begin_install(install);
    }

    fn begin_install(&mut self, run: impl FnOnce(&Release) -> Result<()> + Send + 'static) {
        let (Status::Available(release) | Status::InstallFailed(release)) = &self.status else {
            return;
        };
        let release = Arc::clone(release);
        // A second install would empty the first installer's working directory.
        self.status = Status::Installing;
        self.job = Some(thread::spawn(move || match run(&release) {
            Ok(()) => Status::Installed,
            Err(err) => {
                note!("update not installed: {err:#}");
                Status::InstallFailed(release)
            }
        }));
    }

    pub fn tick(&mut self) {
        if let Some(job) = &self.job {
            if !job.is_finished() {
                return;
            }
            let job = self.job.take().expect("finished update job");
            self.status = job.join().unwrap_or_else(|_| {
                note!("update worker stopped unexpectedly");
                Status::CheckFailed
            });
            self.next = Instant::now()
                + if self.status == Status::CheckFailed {
                    RETRY
                } else {
                    EVERY
                };
        } else if Instant::now() >= self.next {
            self.begin_check(false, check);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn finish(updates: &mut Updater) -> Status {
        let deadline = Instant::now() + Duration::from_secs(3);
        while updates.job.is_some() {
            assert!(Instant::now() < deadline);
            thread::yield_now();
            updates.tick();
        }
        updates.status()
    }

    fn offer() -> Release {
        Release {
            version: "0.9.2".into(),
            url: "local fixture".into(),
            signature: "fixture".into(),
        }
    }

    #[test]
    fn manual_checks_bypass_the_timer_and_clear_withdrawn_offers() {
        let mut updates = Updater::new();
        updates.begin_check(false, || Ok(None));
        assert_eq!(finish(&mut updates), Status::Idle);
        assert!(updates.next > Instant::now() + EVERY - Duration::from_secs(3));
        updates.begin_check(true, || Ok(Some(offer())));
        assert_eq!(updates.status(), Status::Checking);
        updates.begin_check(true, || panic!("duplicate check"));
        updates.begin_install(|_| panic!("nothing offered yet"));
        assert_eq!(finish(&mut updates), Status::Available(offer().into()));
        updates.begin_check(true, || Ok(None));
        assert_eq!(finish(&mut updates), Status::Current);
        updates.begin_install(|_| panic!("stale update"));
        assert!(updates.job.is_none());
    }

    #[test]
    fn a_failed_check_can_be_retried_immediately() {
        let mut updates = Updater::new();
        updates.begin_check(true, || anyhow::bail!("offline"));
        assert_eq!(finish(&mut updates), Status::CheckFailed);
        assert!(updates.next <= Instant::now() + RETRY);
        updates.begin_check(true, || Ok(None));
        assert_eq!(finish(&mut updates), Status::Current);
    }

    #[test]
    fn installing_is_exclusive_and_retry_uses_the_same_signed_offer() {
        let mut updates = Updater::new();
        updates.begin_check(false, || Ok(Some(offer())));
        finish(&mut updates);
        updates.begin_install(|_| anyhow::bail!("download interrupted"));
        assert_eq!(updates.status(), Status::Installing);
        updates.begin_install(|_| panic!("duplicate install"));
        updates.begin_check(true, || panic!("check during installation"));
        assert_eq!(finish(&mut updates), Status::InstallFailed(offer().into()));
        updates.begin_install(|release| {
            assert_eq!(release, &offer());
            Ok(())
        });
        assert_eq!(finish(&mut updates), Status::Installed);
    }
}
