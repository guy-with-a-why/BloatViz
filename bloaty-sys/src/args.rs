use std::ffi::CString;

use crate::error::{BloatyError, RunError};

/// Run Bloaty with raw arguments, exactly as you would when using the Bloaty
/// CLI.
///
/// ### Note
///
/// The first argument passed would normally be the name of the program being
/// run (e.g. "bloaty"), and is thus ignored.
///
/// ### Panics
///
/// Panics if there are more than [`i32::MAX`] arguments. If you run into this
/// in a serious setting, I'll be impressed.
///
/// Also panics if the C++ raises an uncaught exception: notably, this happens when supplied paths do
/// not exist.
pub fn run_bloaty_args(args: &mut [CString]) -> Result<(String, String), RunError> {
    static USE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    let mut arg_ptrs = args
        .iter_mut()
        .map(|a| a.as_ptr().cast_mut())
        .collect::<Vec<_>>();

    let guard = USE_LOCK.lock().map_err(|_| RunError::DataLock)?;
    // SAFETY:
    // We have acquired a lock, so no other thread is attempting to set the callback too.
    unsafe { crate::ffi::set_callback() }.map_err(RunError::SetCallback)?;
    // SAFETY:
    // We have acquired a lock, so no other thread is calling `run_bloaty`, and the callback has been set.
    let br = unsafe {
        crate::ffi::run_bloaty(
            arg_ptrs
                .len()
                .try_into()
                .expect("we should have a maximum of ~15 args, not i32::MAX"),
            arg_ptrs.as_mut_ptr(),
        )
    };

    let mut data = crate::ffi::DATA.lock().map_err(|_| RunError::DataLock)?;
    let (out, err) = if let Some((out, err)) = data.take() {
        (Some(out), Some(err))
    } else {
        (None, None)
    };
    drop(data);
    drop(guard);

    let get_stderr = || {
        err.map(|err| err.into_string().map_err(|_| BloatyError::InvalidOutput))
            .transpose()
    };
    match br {
        0 => {
            // Success!
        }
        1 => {
            // Could not parse options
            return Err(
                BloatyError::ParseOptions(get_stderr()?.unwrap_or_else(|| "".to_owned())).into(),
            );
        }
        2 => {
            // --help or similar
        }
        3 => {
            // Bloaty errored
            return Err(BloatyError::Run(get_stderr()?.unwrap_or_else(|| "".to_owned())).into());
        }
        4 => {
            // Callback could not acquire data lock
            return Err(RunError::CallbackLock);
        }
        5 => {
            // Callback was given a null pointer
            return Err(RunError::NullPointer);
        }
        other => {
            // what
            // The `run_bloaty` function in `bloaty.cpp` should only ever return 0, 1, 2 or 3
            panic!("received an invalid return code from bloaty: {other}")
        }
    }

    let err = get_stderr()?;

    let out = out
        .map(CString::into_string)
        .transpose()
        .map_err(|_| BloatyError::InvalidOutput)?;

    Ok((
        out.ok_or(RunError::MissingData)?,
        err.ok_or(RunError::MissingData)?,
    ))
}
