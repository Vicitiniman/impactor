use std::collections::HashMap;
use std::time::SystemTime;

use omnisette::{AnisetteConfiguration, AnisetteHeaders};
use reqwest::header::{HeaderMap, HeaderValue};

use crate::Error;

#[cfg(test)]
mod compatibility_tests;

#[derive(Debug, Clone)]
pub struct AnisetteData {
    pub base_headers: HashMap<String, String>,
    pub generated_at: SystemTime,
    pub config: AnisetteConfiguration,
}

impl AnisetteData {
    pub async fn new(config: AnisetteConfiguration) -> Result<Self, Error> {
        let mut b = AnisetteHeaders::get_anisette_headers_provider(config.clone())?;
        let base_headers = b.provider.get_authentication_headers().await?;

        Ok(AnisetteData {
            base_headers,
            generated_at: SystemTime::now(),
            config,
        })
    }

    pub fn needs_refresh(&self) -> bool {
        let elapsed = self.generated_at.elapsed().unwrap();
        elapsed.as_secs() > 60
    }

    pub fn is_valid(&self) -> bool {
        let elapsed = self.generated_at.elapsed().unwrap();
        elapsed.as_secs() < 90
    }

    pub async fn refresh(&self) -> Result<Self, crate::Error> {
        Self::new(self.config.clone()).await
    }

    pub fn generate_headers(
        &self,
        cpd: bool,
        client_info: bool,
        app_info: bool,
    ) -> HashMap<String, String> {
        if !self.is_valid() {
            panic!("Invalid data!")
        }

        let mut headers = self.base_headers.clone();
        // User-Agent is an HTTP header, not GrandSlam client-provided data.
        if cpd {
            headers.remove("User-Agent");
        }
        let old_client_info = headers.remove("X-Mme-Client-Info");

        if client_info {
            let client_info = match old_client_info {
                Some(v) if self.config.mode().uses_server_identity() => v,
                Some(v) => {
                    let temp = v.as_str();

                    temp.replace(
                        temp.split('<').nth(3).unwrap().split('>').nth(0).unwrap(),
                        "com.apple.AuthKit/1 (com.apple.akd/1.0)",
                    )
                }
                None => {
                    return headers;
                }
            };
            headers.insert("X-Mme-Client-Info".to_owned(), client_info.to_owned());
        }

        if app_info {
            for (name, value) in omnisette::XCODE_HEADERS {
                headers.insert(name.to_owned(), value.to_owned());
            }
        }

        if cpd {
            headers.insert("bootstrap".to_owned(), "true".to_owned());
            headers.insert("capp".to_owned(), "Xcode".to_owned());
            headers.insert("icscrec".to_owned(), "true".to_owned());
            headers.insert("loc".to_owned(), "en_US".to_owned());
            headers.insert("pbe".to_owned(), "false".to_owned());
            headers.insert("prkgen".to_owned(), "true".to_owned());
            headers.insert("svct".to_owned(), "iCloud".to_owned());
        }

        headers
    }

    pub fn to_plist(&self, cpd: bool, client_info: bool, app_info: bool) -> plist::Dictionary {
        let mut plist = plist::Dictionary::new();
        for (key, value) in self.generate_headers(cpd, client_info, app_info).iter() {
            plist.insert(key.to_owned(), plist::Value::String(value.to_owned()));
        }

        plist
    }

    pub fn get_header(&self, header: &str) -> Result<String, Error> {
        self.generate_headers(true, true, true)
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(header))
            .map(|(_, value)| value)
            .ok_or(Error::DeveloperSessionRequestFailed)
    }

    /// GrandSlam uses the same HTTP identity for init, complete and apptokens.
    pub(super) fn gsa_headers(&self) -> Result<HeaderMap, Error> {
        let mut headers = HeaderMap::new();
        headers.insert("Content-Type", HeaderValue::from_static("text/x-xml-plist"));
        headers.insert("Accept", HeaderValue::from_static("text/x-xml-plist"));
        headers.insert("Connection", HeaderValue::from_static("close"));
        for (name, value) in omnisette::XCODE_HEADERS {
            headers.insert(name, HeaderValue::from_static(value));
        }
        let user_agent = self.user_agent("akd/1.0 CFNetwork/978.0.7 Darwin/18.7.0");
        let client_info = self.get_header("X-Mme-Client-Info")?;
        let serial = self
            .base_headers
            .get("X-Apple-I-SRL-NO")
            .map(String::as_str)
            .unwrap_or(omnisette::DEFAULT_MACOS_SERIAL);
        for (name, value) in [
            ("User-Agent", user_agent.as_str()),
            ("X-Mme-Client-Info", client_info.as_str()),
            ("X-Apple-I-SRL-NO", serial),
        ] {
            headers.insert(
                name,
                HeaderValue::from_str(value).map_err(|_| Error::Parse)?,
            );
        }
        Ok(headers)
    }

    pub fn user_agent(&self, default: &str) -> String {
        if self.config.mode().uses_server_identity() {
            if let Some(value) = self.base_headers.get("User-Agent") {
                return value.clone();
            }
        }
        default.to_string()
    }
}
