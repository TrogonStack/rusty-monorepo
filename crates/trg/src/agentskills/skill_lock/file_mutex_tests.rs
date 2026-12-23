use std::time::Duration;

use super::*;

fn mutex_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".lock");
    PathBuf::from(name)
}

fn age(path: &Path, by: Duration) {
    let file = fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - by).unwrap();
}

#[test]
fn runs_the_body_and_releases_the_mutex() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("lock.json");
    let value = with_file_lock(&target, || 7).unwrap();
    assert_eq!(value, 7, "body result");
    assert!(!mutex_path(&target).exists(), "mutex removed");
    let mut recover = mutex_path(&target).into_os_string();
    recover.push(".recover");
    assert!(!PathBuf::from(recover).exists(), "no recover file left");
}

#[test]
fn the_mutex_holds_a_pid_token_while_the_body_runs() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("lock.json");
    let token = with_file_lock(&target, || fs::read_to_string(mutex_path(&target)).unwrap()).unwrap();
    let (pid, random) = token.split_once(':').unwrap();
    assert_eq!(pid, std::process::id().to_string(), "pid prefix");
    assert_eq!(random.len(), 12, "12 hex digits");
}

#[test]
fn a_stale_mutex_is_broken() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("lock.json");
    let mutex = mutex_path(&target);
    fs::write(&mutex, "999999:deadbeef0000").unwrap();
    age(&mutex, Duration::from_secs(60));
    assert_eq!(
        with_file_lock(&target, || "ok").unwrap(),
        "ok",
        "acquired after breaking"
    );
    assert!(!mutex.exists(), "mutex released");
}

#[test]
fn a_directory_at_the_mutex_path_is_busy_immediately() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("lock.json");
    fs::create_dir(mutex_path(&target)).unwrap();
    let started = Instant::now();
    let error = with_file_lock(&target, || ()).unwrap_err();
    assert!(matches!(error, LockError::Busy { .. }), "busy: {error}");
    assert!(started.elapsed() < Duration::from_secs(2), "no waiting for the timeout");
}

#[test]
fn a_missing_parent_directory_is_an_io_error() {
    let dir = tempfile::tempdir().unwrap();
    let error = with_file_lock(&dir.path().join("missing/lock.json"), || ()).unwrap_err();
    assert!(matches!(error, LockError::Io { .. }), "io: {error}");
}

#[test]
fn concurrent_holders_never_overlap() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("lock.json");
    let counter = dir.path().join("counter");
    fs::write(&counter, "0").unwrap();
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let target = target.clone();
            let counter = counter.clone();
            std::thread::spawn(move || {
                for _ in 0..5 {
                    with_file_lock(&target, || {
                        let current: u32 = fs::read_to_string(&counter).unwrap().parse().unwrap();
                        sleep(Duration::from_millis(1));
                        fs::write(&counter, (current + 1).to_string()).unwrap();
                    })
                    .unwrap();
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(fs::read_to_string(&counter).unwrap(), "20", "every increment survived");
}
