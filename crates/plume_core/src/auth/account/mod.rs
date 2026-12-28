mod login;
mod token;
mod two_factor_auth;

use aes::cipher::BlockModeDecrypt;
use cbc::cipher::{KeyIvInit, block_padding::Pkcs7};
use hmac::{Hmac, KeyInit, Mac};
use reqwest::Response;
use sha2::Sha256;
use srp::ClientVerifier;

use crate::Error;

pub async fn parse_response(
    res: Result<Response, reqwest::Error>,
) -> Result<plist::Dictionary, Error> {
    let res = res?;
    let status = res.status();

    if !status.is_success() {
        return Err(Error::GeneralHttpError {
            url: res.url().to_string(),
            status: status.as_u16(),
            // body: res.text().await?,
        });
    }

    let text = res.text().await?;
    let mut res: plist::Dictionary = plist::from_bytes(text.as_bytes())?;
    let res = res.remove("Response").ok_or(Error::Parse)?;
    match res {
        plist::Value::Dictionary(dict) => Ok(dict),
        _ => Err(crate::Error::Parse),
    }
}

pub fn check_error(res: &plist::Dictionary) -> Result<(), Error> {
    let res = match res.get("Status") {
        Some(plist::Value::Dictionary(d)) => d,
        _ => &res,
    };

    let code = res
        .get("ec")
        .and_then(plist::Value::as_signed_integer)
        .ok_or(Error::Parse)?;
    if code != 0 {
        return Err(Error::AuthSrpWithMessage(
            code,
            res.get("em")
                .and_then(plist::Value::as_string)
                .unwrap_or("Authentication failed")
                .to_owned(),
        ));
    }

    Ok(())
}

#[test]
fn compatibility_init_rejection_is_reported_before_challenge_fields_are_required() {
    use plist::{Dictionary, Value};

    let mut response = Dictionary::new();
    let mut status = Dictionary::new();
    status.insert("ec".into(), (-20970).into());
    status.insert("em".into(), "Sign-in rejected".into());
    response.insert("Status".into(), Value::Dictionary(status));
    assert!(matches!(
        check_error(&response),
        Err(Error::AuthSrpWithMessage(-20970, message)) if message == "Sign-in rejected"
    ));
    assert!(matches!(check_error(&Dictionary::new()), Err(Error::Parse)));
}

pub fn decrypt_cbc(usr: &ClientVerifier<Sha256>, data: &[u8]) -> Vec<u8> {
    let extra_data_key = create_session_key(usr, "extra data key:");
    let extra_data_iv = create_session_key(usr, "extra data iv:");
    let extra_data_iv = &extra_data_iv[..16];

    cbc::Decryptor::<aes::Aes256>::new_from_slices(&extra_data_key, extra_data_iv)
        .unwrap()
        .decrypt_padded_vec::<Pkcs7>(&data)
        .unwrap()
}

pub fn create_session_key(usr: &ClientVerifier<Sha256>, name: &str) -> Vec<u8> {
    Hmac::<Sha256>::new_from_slice(&usr.key())
        .unwrap()
        .chain_update(name.as_bytes())
        .finalize()
        .into_bytes()
        .to_vec()
}
