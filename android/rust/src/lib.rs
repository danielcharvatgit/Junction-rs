//! JNI entry points of `re.sonny.junction.Core` (android/app/src/main/java/re/sonny/junction/Core.java).
//!
//! The Android UI is written with Android's own widgets; what it shows and in
//! which order comes from here, through `junction-core`. On error a native
//! method returns null and leaves the Java exception (if any) pending.

use jni::objects::{JClass, JObject, JObjectArray, JString};
use jni::sys::{jobjectArray, jsize, jstring};
use jni::JNIEnv;

type Result<T> = jni::errors::Result<T>;

fn new_string(env: &mut JNIEnv, value: &str) -> jstring {
    env.new_string(value)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

fn read_string(env: &mut JNIEnv, value: &JString) -> Result<String> {
    if value.is_null() {
        return Ok(String::new());
    }
    Ok(env.get_string(value)?.into())
}

fn read_strings(env: &mut JNIEnv, array: &JObjectArray) -> Result<Vec<String>> {
    if array.is_null() {
        return Ok(Vec::new());
    }
    let len = env.get_array_length(array)?;
    let mut out = Vec::with_capacity(len as usize);
    for index in 0..len {
        let item = JString::from(env.get_object_array_element(array, index)?);
        // Null elements are skipped.
        if !item.is_null() {
            out.push(read_string(env, &item)?);
        }
        env.delete_local_ref(item)?;
    }
    Ok(out)
}

fn new_strings(env: &mut JNIEnv, values: &[String]) -> Result<jobjectArray> {
    let array = env.new_object_array(values.len() as jsize, "java/lang/String", JObject::null())?;
    for (index, value) in values.iter().enumerate() {
        let item = env.new_string(value)?;
        env.set_object_array_element(&array, index as jsize, &item)?;
        env.delete_local_ref(item)?;
    }
    Ok(array.into_raw())
}

fn or_null(result: Result<jobjectArray>) -> jobjectArray {
    result.unwrap_or(std::ptr::null_mut())
}

/// `static native String name()` — "Junction Rust"
#[no_mangle]
pub extern "system" fn Java_re_sonny_junction_Core_name(mut env: JNIEnv, _: JClass) -> jstring {
    new_string(&mut env, junction_core::NAME)
}

/// `static native String version()` — "1.13.1"
#[no_mangle]
pub extern "system" fn Java_re_sonny_junction_Core_version(mut env: JNIEnv, _: JClass) -> jstring {
    new_string(&mut env, junction_core::VERSION)
}

/// `static native String defaultMessage()`
#[no_mangle]
pub extern "system" fn Java_re_sonny_junction_Core_defaultMessage(
    mut env: JNIEnv,
    _: JClass,
) -> jstring {
    new_string(&mut env, junction_core::DEFAULT_MESSAGE)
}

/// `static native String[] classify(String input)`: `{location, scheme,
/// contentType}`, or an empty array when the text holds no link.
#[no_mangle]
pub extern "system" fn Java_re_sonny_junction_Core_classify(
    mut env: JNIEnv,
    _: JClass,
    input: JString,
) -> jobjectArray {
    let result = read_string(&mut env, &input).and_then(|input| {
        let fields = match junction_core::link::classify(&input) {
            Some(link) => vec![link.location, link.scheme, link.content_type],
            None => Vec::new(),
        };
        new_strings(&mut env, &fields)
    });
    or_null(result)
}

/// `static native String[] order(String[] candidates, String[] recent, String own)`
#[no_mangle]
pub extern "system" fn Java_re_sonny_junction_Core_order(
    mut env: JNIEnv,
    _: JClass,
    candidates: JObjectArray,
    recent: JObjectArray,
    own: JString,
) -> jobjectArray {
    let result = (|| {
        let candidates = read_strings(&mut env, &candidates)?;
        let recent = read_strings(&mut env, &recent)?;
        let own = read_string(&mut env, &own)?;
        let ordered = junction_core::options::order(&candidates, &recent, &own);
        new_strings(&mut env, &ordered)
    })();
    or_null(result)
}

/// `static native String[] remember(String[] recent, String key)`
#[no_mangle]
pub extern "system" fn Java_re_sonny_junction_Core_remember(
    mut env: JNIEnv,
    _: JClass,
    recent: JObjectArray,
    key: JString,
) -> jobjectArray {
    let result = (|| {
        let recent = read_strings(&mut env, &recent)?;
        let key = read_string(&mut env, &key)?;
        new_strings(&mut env, &junction_core::options::remember(&recent, &key))
    })();
    or_null(result)
}
