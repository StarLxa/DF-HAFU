//! A single HTTPS authority, or loopback-only HTTP for local development.
#[derive(Clone)]
pub(crate) struct Site(Option<String>);

impl Site {
    pub(crate) fn configured() -> Self {
        match std::env::var("HAFU_HTTPS_HOST") {
            Ok(host) => {
                Self::https(host).expect("HAFU_HTTPS_HOST 必须是规范的主机名或 IP，可带非默认端口")
            }
            Err(std::env::VarError::NotPresent) if std::env::var_os("HAFU_HTTPS").is_some() => {
                Self::https("df.dn7.cn".to_owned()).unwrap()
            }
            Err(std::env::VarError::NotPresent) => Self(None),
            Err(_) => panic!("HAFU_HTTPS_HOST 编码错误"),
        }
    }

    fn https(host: String) -> Option<Self> {
        let origin = format!("https://{host}");
        let url = reqwest::Url::parse(&origin).ok()?;
        (url.origin().ascii_serialization() == origin && url.port() != Some(0))
            .then_some(Self(Some(host)))
    }

    pub(crate) fn secure(&self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn allows(&self, host: &str, origin: &str) -> bool {
        if let Some(expected) = &self.0 {
            host == expected && origin.strip_prefix("https://") == Some(host)
        } else {
            matches!(host.split_once(':'), Some(("127.0.0.1" | "localhost", port))
                if port.parse::<std::num::NonZeroU16>().is_ok())
                && origin.strip_prefix("http://") == Some(host)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ip_https_requires_exact_host_and_origin() {
        for host in ["192.0.2.1", "192.0.2.1:8443", "ledger.example"] {
            let site = Site::https(host.into()).unwrap();
            assert!(site.secure());
            assert!(site.allows(host, &format!("https://{host}")));
            assert!(!site.allows(host, &format!("http://{host}")));
            assert!(!site.allows(host, "https://df.dn7.cn"));
            assert!(!site.allows("df.dn7.cn", &format!("https://{host}")));
            assert!(!site.allows(host, ""));
        }
        for host in [
            "",
            "https://example.com",
            "example.com/path",
            "user@test.invalid",
            "example.com:0",
            "example.com:99999",
            "example.com:443",
            "example.com#x",
        ] {
            assert!(Site::https(host.into()).is_none());
        }
    }

    #[test]
    fn development_stays_local() {
        let site = Site(None);
        assert!(!site.secure());
        assert!(site.allows("localhost:3210", "http://localhost:3210"));
        assert!(site.allows("127.0.0.1:3210", "http://127.0.0.1:3210"));
        assert!(!site.allows("192.0.2.1:3210", "http://192.0.2.1:3210"));
        assert!(!site.allows("localhost:3210", "http://localhost:3200"));
    }
}
