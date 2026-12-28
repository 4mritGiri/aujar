//! What `Linked.kt` calls. An error becomes an exception with the same words.

// Only the names of the functions need it: Android finds them by these.
#![allow(unsafe_code)]

use crate::Phone;
use aujar_link::{LinkError, keys::Key};
use jni::{
    Env, EnvUnowned,
    errors::{ErrorPolicy, ThrowRuntimeExAndDefault},
    objects::{JByteArray, JObject, JString},
    sys::{jboolean, jint},
};
use std::{path::Path, sync::OnceLock, time::Duration};

/// One for the whole app: its window and its service use the same.
static PHONE: OnceLock<Phone> = OnceLock::new();

#[derive(Debug, thiserror::Error)]
enum Fault {
    #[error("{0}")]
    Link(#[from] LinkError),
    #[error("{0}")]
    Android(#[from] jni::errors::Error),
    #[error("The app gave something that does not fit")]
    Given,
}

/// The words of the error go to the page as they are.
struct Throw;

impl<T: Default> ErrorPolicy<T, Fault> for Throw {
    type Captures<'env: 'call, 'call> = ();

    fn on_error<'env: 'call, 'call>(
        env: &mut Env<'env>,
        _: &mut Self::Captures<'env, 'call>,
        error: Fault,
    ) -> jni::errors::Result<T> {
        if !env.exception_check() {
            // It is an error by itself that something was thrown.
            let _ = env.throw(error.to_string());
        }

        Ok(T::default())
    }

    fn on_panic<'env: 'call, 'call>(
        env: &mut Env<'env>,
        captures: &mut Self::Captures<'env, 'call>,
        payload: Box<dyn std::any::Any + Send + 'static>,
    ) -> jni::errors::Result<T> {
        <ThrowRuntimeExAndDefault as ErrorPolicy<T, Fault>>::on_panic(env, captures, payload)
    }
}

fn phone() -> Result<&'static Phone, Fault> {
    PHONE.get().ok_or(Fault::Link(LinkError::Off))
}

/// `lock` is what the book of the phone is encrypted with. Whether the phone belongs to a computer.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_aujar_notes_Native_open<'l>(
    mut env: EnvUnowned<'l>,
    _: JObject<'l>,
    root: JString<'l>,
    lock: JByteArray<'l>,
) -> jboolean {
    env.with_env(|env: &mut Env| -> Result<jboolean, Fault> {
        let root = root.try_to_string(env)?;
        let lock: [u8; 32] = zeroize::Zeroizing::new(env.convert_byte_array(&lock)?)
            .as_slice()
            .try_into()
            .map_err(|_| Fault::Given)?;

        let phone = PHONE.get_or_init(|| Phone::new(Path::new(&root), Key(lock)));

        phone.set_lock(Key(lock));
        Ok(phone.start()?)
    })
    .resolve::<Throw>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_aujar_notes_Native_join<'l>(
    mut env: EnvUnowned<'l>,
    _: JObject<'l>,
    code: JString<'l>,
    name: JString<'l>,
) -> JString<'l> {
    env.with_env(|env: &mut Env| -> Result<JString, Fault> {
        let (code, name) = (code.try_to_string(env)?, name.try_to_string(env)?);

        Ok(env.new_string(phone()?.join(&code, &name)?)?)
    })
    .resolve::<Throw>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_aujar_notes_Native_cancel<'l>(
    mut env: EnvUnowned<'l>,
    _: JObject<'l>,
) {
    env.with_env(|_| -> Result<(), Fault> {
        phone()?.cancel();
        Ok(())
    })
    .resolve::<Throw>();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_aujar_notes_Native_write<'l>(
    mut env: EnvUnowned<'l>,
    _: JObject<'l>,
    path: JString<'l>,
    bytes: JByteArray<'l>,
) {
    env.with_env(|env: &mut Env| -> Result<(), Fault> {
        let path = path.try_to_string(env)?;

        Ok(phone()?.write(&path, &env.convert_byte_array(&bytes)?)?)
    })
    .resolve::<Throw>();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_aujar_notes_Native_keys<'l>(
    mut env: EnvUnowned<'l>,
    _: JObject<'l>,
) -> JByteArray<'l> {
    env.with_env(|env: &mut Env| -> Result<JByteArray, Fault> {
        Ok(env.byte_array_from_slice(&phone()?.keys()?)?)
    })
    .resolve::<Throw>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_aujar_notes_Native_view<'l>(
    mut env: EnvUnowned<'l>,
    _: JObject<'l>,
) -> JString<'l> {
    env.with_env(|env: &mut Env| -> Result<JString, Fault> { Ok(env.new_string(phone()?.view())?) })
        .resolve::<Throw>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_aujar_notes_Native_hurry<'l>(
    mut env: EnvUnowned<'l>,
    _: JObject<'l>,
) {
    env.with_env(|_| -> Result<(), Fault> {
        phone()?.hurry();
        Ok(())
    })
    .resolve::<Throw>();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_aujar_notes_Native_rest<'l>(
    mut env: EnvUnowned<'l>,
    _: JObject<'l>,
    rests: jboolean,
) {
    env.with_env(|_| -> Result<(), Fault> {
        phone()?.rest(rests);
        Ok(())
    })
    .resolve::<Throw>();
}

/// Waits for what happens, `seconds` at most.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_aujar_notes_Native_next<'l>(
    mut env: EnvUnowned<'l>,
    _: JObject<'l>,
    seconds: jint,
) -> JString<'l> {
    env.with_env(|env: &mut Env| -> Result<JString, Fault> {
        let most = Duration::from_secs(u64::from(seconds.max(0).unsigned_abs()));

        Ok(env.new_string(phone()?.next(most)?)?)
    })
    .resolve::<Throw>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_aujar_notes_Native_leave<'l>(
    mut env: EnvUnowned<'l>,
    _: JObject<'l>,
) {
    env.with_env(|_| -> Result<(), Fault> { Ok(phone()?.leave()?) })
        .resolve::<Throw>();
}
