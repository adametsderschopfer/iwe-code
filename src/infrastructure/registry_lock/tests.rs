use super::*;

#[test]
fn ending_a_transaction_releases_the_lock_while_a_duplicate_is_open() {
    let temp = tempfile::tempdir().unwrap();
    let lock = RegistryLock::acquire(temp.path(), "registry.lock").unwrap();
    let duplicate = lock.0.try_clone().unwrap();
    drop(lock);
    let next = fs::File::options()
        .read(true)
        .write(true)
        .open(temp.path().join("registry.lock"))
        .unwrap();
    next.try_lock().unwrap();
    drop(duplicate);
}
