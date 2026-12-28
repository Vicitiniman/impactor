use super::*;
use crate::AnisetteMode;

const CLIENT_INFO: &str = "<Mac15,7> <Mac OS X;27.0;26A> <ServerAuthKit/1>";
const USER_AGENT: &str = "akd/1.0 CFNetwork/3860.1.1 Darwin/26.0.0";

fn data(mode: AnisetteMode) -> AnisetteData {
    AnisetteData {
        base_headers: HashMap::from([
            ("X-Mme-Client-Info".into(), CLIENT_INFO.into()),
            ("User-Agent".into(), USER_AGENT.into()),
            ("X-Apple-I-MD".into(), "CaseSensitiveOTP".into()),
        ]),
        generated_at: SystemTime::now(),
        config: AnisetteConfiguration::default().set_mode(mode),
    }
}

#[test]
fn compatibility_identity_is_preserved_for_all_optional_modes() {
    for mode in AnisetteMode::ALL
        .into_iter()
        .filter(|m| *m != AnisetteMode::Standard)
    {
        let data = data(mode);
        assert_eq!(data.get_header("x-MME-client-INFO").unwrap(), CLIENT_INFO);
        assert_eq!(data.get_header("x-apple-i-md").unwrap(), "CaseSensitiveOTP");
        assert_eq!(data.user_agent("Xcode"), USER_AGENT);
        let headers = data.generate_headers(false, true, true);
        assert_eq!(headers["X-Mme-Client-Info"], CLIENT_INFO);
        assert_eq!(headers["User-Agent"], USER_AGENT);
        assert_eq!(headers["X-Apple-App-Info"], "com.apple.gs.xcode.auth");
        // Refresh retains the chosen mode and therefore its server and cache.
        assert_eq!(data.config.clone().mode(), mode);
    }
}

#[test]
fn compatibility_standard_keeps_existing_identity_and_user_agent_rules() {
    let mut data = data(AnisetteMode::Standard);
    data.base_headers.remove("User-Agent");
    assert_eq!(data.user_agent("Xcode"), "Xcode");
    assert_eq!(
        data.get_header("x-mme-client-info").unwrap(),
        "<Mac15,7> <Mac OS X;27.0;26A> <com.apple.AuthKit/1 (com.apple.akd/1.0)>"
    );
    assert_eq!(data.get_header("x-apple-i-md").unwrap(), "CaseSensitiveOTP");
}

#[test]
fn compatibility_standard_remote_keeps_the_replacement_agent_through_sign_in_and_2fa() {
    let mut data = data(AnisetteMode::Standard);
    let client_info =
        "<MacBookPro17,1> <Mac OS X;27.2.1;26B131> <com.apple.AuthKit/1 (com.apple.akd/1.0)>";
    let user_agent = "akd/1.0 CFNetwork/3896.200.61 Darwin/27.2.0";
    data.base_headers
        .insert("X-Mme-Client-Info".into(), client_info.into());
    data.base_headers
        .insert("User-Agent".into(), user_agent.into());

    let login = data.gsa_headers().unwrap();
    assert_eq!(login["X-Mme-Client-Info"], client_info);
    assert_eq!(login["User-Agent"], user_agent);
    let two_factor = data.generate_headers(false, true, true);
    assert_eq!(two_factor["X-Mme-Client-Info"], client_info);
    assert_eq!(data.user_agent("Xcode"), user_agent);
    assert!(!data.to_plist(true, false, false).contains_key("User-Agent"));
}

#[test]
fn compatibility_cpd_omits_http_identity_headers() {
    let data = data(AnisetteMode::Iloader);
    let cpd = data.to_plist(true, false, false);
    assert!(!cpd.contains_key("User-Agent"));
    assert!(!cpd.contains_key("X-Mme-Client-Info"));
    assert_eq!(cpd["X-Apple-I-MD"].as_string(), Some("CaseSensitiveOTP"));
    assert_eq!(cpd["bootstrap"].as_string(), Some("true"));
    assert_eq!(cpd["capp"].as_string(), Some("Xcode"));
    assert_eq!(cpd["loc"].as_string(), Some("en_US"));
}

#[test]
fn compatibility_login_and_token_requests_use_the_provisioning_identity() {
    for mode in AnisetteMode::ALL {
        let mut data = data(mode);
        let headers = data.gsa_headers().unwrap();
        assert_eq!(headers["Accept"], "text/x-xml-plist");
        assert_eq!(headers["Content-Type"], "text/x-xml-plist");
        assert_eq!(headers["Connection"], "close");
        assert_eq!(headers["X-Apple-I-SRL-NO"], "C02000000000");
        assert_eq!(headers["X-Apple-Client-App-Name"], "Xcode");
        assert_eq!(headers["X-Apple-I-Client-Bundle-Id"], "com.apple.dt.Xcode");
        assert_eq!(headers["X-Xcode-Version"], "27.0 (27A5218g)");
        assert_eq!(headers["X-Apple-App-Info"], "com.apple.gs.xcode.auth");
        let app = data.generate_headers(false, true, true);
        for (name, _) in omnisette::XCODE_HEADERS {
            assert_eq!(headers[name], app[name].as_str());
        }
        if mode.uses_server_identity() {
            assert_eq!(headers["User-Agent"], USER_AGENT);
            assert_eq!(headers["X-Mme-Client-Info"], CLIENT_INFO);
        }
        data.base_headers
            .insert("X-Apple-I-SRL-NO".into(), "CustomSerial".into());
        assert_eq!(
            data.gsa_headers().unwrap()["X-Apple-I-SRL-NO"],
            "CustomSerial"
        );
    }
}
