//! The `minify()` function for Blade templates, as PHP's helper is in Blade: `{{ minify('css/app.css') }}`
//! writes the URL of the asset route.
//!
//! [`MinifyServiceProvider`](crate::laravel::MinifyServiceProvider) registers it with oxblade when
//! the application also runs `oxblade_laravel::BladeServiceProvider`. Outside an application's
//! request, or with the asset route disabled, the template fails to render with the helper's
//! message, as PHP's throws.

use std::sync::Arc;

use oxblade::{
    check::Signature,
    engine::EnvironmentBuilder,
    error::{Error, ErrorKind},
    loader::Loader,
    shape::TypeDesc,
    value::Value,
};

use crate::laravel::minify;

/// Registers `minify(file)` with a Blade environment: a helper of one string that returns a string.
#[must_use]
pub fn register<L: Loader>(builder: EnvironmentBuilder<L>) -> EnvironmentBuilder<L> {
    builder.helper_with_signature(
        "minify",
        Arc::new(|arguments: &[Value<'_>]| {
            let file = match arguments.first() {
                Some(value) => value.as_str().unwrap_or_default(),
                None => {
                    return Err(Error::new(
                        ErrorKind::Render,
                        "minify() needs the path of a stylesheet or a script, such as 'css/app.css'",
                        None,
                    ));
                }
            };

            match minify(file) {
                Ok(url) => Ok(Value::string(url)),
                Err(error) => Err(Error::new(ErrorKind::Render, error.to_string(), None)),
            }
        }),
        Signature::new(vec![TypeDesc::String], TypeDesc::String),
    )
}
