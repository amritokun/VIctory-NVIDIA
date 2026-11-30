//! A memory admission decision belongs to one PSO creation attempt.

/// The guard can put off creation before any driver call.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::pipeline) enum CreateError<E> {
    Deferred,
    Driver(E),
}

/// Only a deferral leaves the queue entry open for a later attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pipeline) enum BuildError {
    Deferred,
    Unavailable,
}

pub(super) fn create_with_permit<T, E, P>(
    admit: impl FnOnce() -> Option<P>,
    create: impl FnOnce() -> Result<T, E>,
) -> Result<T, CreateError<E>> {
    let _permit = admit().ok_or(CreateError::Deferred)?;
    create().map_err(CreateError::Driver)
}

pub(in crate::pipeline) fn finish_creation<T, E>(
    result: Result<T, CreateError<E>>,
    driver_failure: impl FnOnce(E) -> Option<T>,
) -> Result<T, BuildError> {
    match result {
        Ok(pso) => Ok(pso),
        Err(CreateError::Deferred) => Err(BuildError::Deferred),
        Err(CreateError::Driver(error)) => driver_failure(error).ok_or(BuildError::Unavailable),
    }
}

pub(in crate::pipeline) fn rect_gs_failure<T, E>(
    result: &Result<T, CreateError<E>>,
    has_gs: bool,
) -> Option<&E> {
    match result {
        Err(CreateError::Driver(error)) if has_gs => Some(error),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INVALID_ARG: u32 = 0x8007_0057;
    const OUT_OF_MEMORY: u32 = 0x8007_000e;

    #[test]
    fn pso_creation_defer_skips_driver_and_next_attempt_keeps_real_errors() {
        let deferred = create_with_permit(|| None::<()>, || -> Result<u32, u32> {
            panic!("Create after a denied permit");
        });
        assert_eq!(rect_gs_failure(&deferred, true), None);
        assert_eq!(
            finish_creation(deferred, |_| panic!("driver diagnostics or retry after a denied permit")),
            Err(BuildError::Deferred),
        );

        let refused = create_with_permit(|| Some(()), || Err::<u32, _>(INVALID_ARG));
        assert_eq!(rect_gs_failure(&refused, true), Some(&INVALID_ARG));
        assert_eq!(rect_gs_failure(&refused, false), None);
        assert_eq!(
            finish_creation(refused, |error| {
                assert_eq!(error, INVALID_ARG);
                None
            }),
            Err(BuildError::Unavailable),
        );

        let oom = create_with_permit(|| Some(()), || Err::<u32, _>(OUT_OF_MEMORY));
        assert_eq!(oom, Err(CreateError::Driver(OUT_OF_MEMORY)));
        assert_eq!(
            finish_creation(oom, |error| {
                assert_eq!(error, OUT_OF_MEMORY);
                None
            }),
            Err(BuildError::Unavailable),
        );

        let made = create_with_permit(|| Some(()), || Ok::<_, u32>(42));
        assert_eq!(finish_creation(made, |_| panic!("diagnostics after success")), Ok(42));
    }

    #[test]
    fn pso_creation_results_belong_to_each_attempt_across_threads() {
        let rendezvous = std::sync::Barrier::new(2);
        std::thread::scope(|threads| {
            let denied = threads.spawn(|| {
                let deferred = create_with_permit(|| None::<()>, || Ok::<_, u32>(99));
                rendezvous.wait();
                rendezvous.wait();
                assert_eq!(
                    finish_creation(deferred, |_| panic!("driver diagnostics on the denied thread")),
                    Err(BuildError::Deferred),
                );
            });
            let admitted = threads.spawn(|| {
                rendezvous.wait();
                let failed = create_with_permit(|| Some(()), || Err::<u32, _>(OUT_OF_MEMORY));
                rendezvous.wait();
                assert_eq!(
                    finish_creation(failed, |error| {
                        assert_eq!(error, OUT_OF_MEMORY);
                        Some(7)
                    }),
                    Ok(7),
                );
            });
            denied.join().unwrap();
            admitted.join().unwrap();
        });
    }
}
