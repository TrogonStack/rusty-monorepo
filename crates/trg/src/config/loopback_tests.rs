use super::*;

#[test]
fn loopback_addresses_are_accepted() {
    for text in ["127.0.0.1:7878", "127.0.0.2:1", "[::1]:7878"] {
        let addr: LoopbackAddr = text.parse().expect(text);
        assert_eq!(addr.to_string(), text);
    }
}

#[test]
fn an_address_other_machines_can_reach_is_refused() {
    for text in ["0.0.0.0:7878", "192.168.1.5:7878", "[::]:7878", "10.0.0.1:80"] {
        let error = text.parse::<LoopbackAddr>().expect_err(text);
        assert!(matches!(error, LoopbackAddrError::NotLoopback(_)), "{text}: {error}");
    }
}

#[test]
fn a_name_is_not_an_address() {
    let error = "localhost:7878"
        .parse::<LoopbackAddr>()
        .expect_err("a hostname can resolve anywhere");
    assert!(matches!(error, LoopbackAddrError::Malformed { .. }), "{error}");
}

#[test]
fn the_config_file_cannot_name_a_non_loopback_address() {
    #[derive(Debug, Deserialize)]
    struct Probe {
        #[allow(dead_code)]
        listen: LoopbackAddr,
    }
    let error = toml::from_str::<Probe>("listen = \"0.0.0.0:7878\"").expect_err("refused while parsing");
    assert!(error.to_string().contains("not a loopback address"), "{error}");
}

#[test]
fn port_zero_is_refused_because_no_host_could_connect_to_it() {
    let error = "127.0.0.1:0".parse::<LoopbackAddr>().expect_err("port 0");
    assert!(matches!(error, LoopbackAddrError::PortZero(_)), "{error}");
}
