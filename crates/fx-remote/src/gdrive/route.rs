//! Where requests to Google go. Unit tests point them at a loopback stub.

use reqwest::Request;

#[cfg(not(test))]
pub(super) fn reroute(request: Request) -> Request {
    request
}

#[cfg(test)]
thread_local! {
    /// Port 9 answers nothing, so a test without a stub never reaches Google.
    static PORT: std::cell::Cell<u16> = const { std::cell::Cell::new(9) };
}

#[cfg(test)]
pub(super) fn point_at(port: u16) {
    PORT.set(port);
}

#[cfg(test)]
pub(super) fn reroute(mut request: Request) -> Request {
    let url = request.url_mut();
    url.set_scheme("http").expect("http is a valid scheme");
    url.set_host(Some("127.0.0.1")).expect("a valid host");
    url.set_port(Some(PORT.get()))
        .expect("a port fits an http URL");
    request
}
