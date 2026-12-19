use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::serve::Listener;
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::service::TowerToHyperService;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::time::{sleep, timeout};

/// Limits for connections, whatever is sent over them. The time for a request whose headers
/// have arrived is limited by the router.
#[derive(Debug, Clone, Copy)]
pub struct ConnectionLimits {
    /// Further clients wait until another connection ends.
    pub open: usize,
    /// How long a client may take to send the headers of its next request. This also ends
    /// connections without requests.
    pub header_time: Duration,
    /// No new request is accepted on a connection of this age.
    pub age: Duration,
    /// How long the last response may take after that.
    pub last_response: Duration,
}

impl Default for ConnectionLimits {
    fn default() -> Self {
        Self {
            open: 256,
            header_time: Duration::from_secs(10),
            age: Duration::from_secs(60),
            // More than the router allows for a request.
            last_response: Duration::from_secs(60),
        }
    }
}

/// Serves connections for ever. Unlike `axum::serve`, this does not let slow or silent
/// clients keep their connections.
pub async fn serve(mut listener: TcpListener, router: Router, limits: ConnectionLimits) {
    let open = Arc::new(Semaphore::new(limits.open));
    // The semaphore is never closed, so this loop does not end.
    while let Ok(permit) = Arc::clone(&open).acquire_owned().await {
        // This also waits and tries again if there is an error.
        let (stream, _) = Listener::accept(&mut listener).await;
        let router = router.clone();
        tokio::spawn(async move {
            handle(stream, router, limits).await;
            drop(permit);
        });
    }
}

async fn handle(stream: TcpStream, router: Router, limits: ConnectionLimits) {
    let connection = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(limits.header_time)
        .serve_connection(TokioIo::new(stream), TowerToHyperService::new(router));
    let mut connection = pin!(connection);
    // Errors are the client's fault or a lost connection, so there is nothing to do.
    tokio::select! {
        _ = connection.as_mut() => return,
        () = sleep(limits.age) => connection.as_mut().graceful_shutdown(),
    }
    let _ = timeout(limits.last_response, connection).await;
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::net::SocketAddr;
    use std::time::Instant;

    use axum::routing::get;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    const REQUEST: &[u8] = b"GET / HTTP/1.1\r\nhost: localhost\r\n\r\n";
    /// Longer than any test should take.
    const LONG: Duration = Duration::from_secs(60);

    const LIMITS: ConnectionLimits = ConnectionLimits {
        open: 100,
        header_time: LONG,
        age: LONG,
        last_response: LONG,
    };

    async fn start(limits: ConnectionLimits) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let router = Router::new()
            .route("/", get(async || "hello"))
            // Far more than the buffers of a connection hold.
            .route("/large", get(async || vec![0; 64 * 1024 * 1024]));
        tokio::spawn(serve(listener, router, limits));
        address
    }

    /// Reads until the server closes the connection.
    async fn read_to_end(stream: &mut TcpStream) -> Vec<u8> {
        let mut bytes = Vec::new();
        // Being closed with unread data can also show up as an error.
        let _ = timeout(LONG / 4, stream.read_to_end(&mut bytes))
            .await
            .expect("the server should have closed the connection");
        bytes
    }

    async fn read_hello(stream: &mut TcpStream) {
        let mut bytes = Vec::new();
        while !bytes.ends_with(b"hello") {
            let read = timeout(LONG / 4, stream.read_buf(&mut bytes)).await;
            assert!(read.unwrap().unwrap() > 0, "closed too early");
        }
    }

    #[tokio::test]
    async fn slow_and_silent_clients_are_disconnected() {
        let address = start(ConnectionLimits {
            header_time: Duration::from_millis(300),
            ..LIMITS
        })
        .await;
        let silent = async {
            let mut stream = TcpStream::connect(address).await.unwrap();
            read_to_end(&mut stream).await;
        };
        let idle = async {
            let mut stream = TcpStream::connect(address).await.unwrap();
            stream.write_all(REQUEST).await.unwrap();
            read_hello(&mut stream).await;
            read_to_end(&mut stream).await;
        };
        // Single bytes do not extend the time.
        let slow = async {
            let mut stream = TcpStream::connect(address).await.unwrap();
            let begin = Instant::now();
            stream.write_all(b"GET / HTTP/1.1\r\nx: ").await.unwrap();
            while stream.write_all(b"x").await.is_ok() {
                assert!(begin.elapsed() < LONG / 4, "still connected");
                sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::join!(silent, idle, slow);
    }

    #[tokio::test]
    async fn clients_wait_while_too_many_connections_are_open() {
        let address = start(ConnectionLimits { open: 2, ..LIMITS }).await;
        let mut open = Vec::new();
        for _ in 0..2 {
            let mut stream = TcpStream::connect(address).await.unwrap();
            stream.write_all(REQUEST).await.unwrap();
            read_hello(&mut stream).await;
            open.push(stream);
        }
        let mut third = TcpStream::connect(address).await.unwrap();
        third.write_all(REQUEST).await.unwrap();
        let early = timeout(Duration::from_millis(300), third.readable()).await;
        assert!(early.is_err(), "the third connection was served");
        open.pop();
        read_hello(&mut third).await;
    }

    #[tokio::test]
    async fn old_connections_end_even_if_the_client_does_not_read() {
        let address = start(ConnectionLimits {
            open: 1,
            age: Duration::from_millis(200),
            last_response: Duration::from_millis(200),
            ..LIMITS
        })
        .await;
        let mut stuck = TcpStream::connect(address).await.unwrap();
        stuck
            .write_all(b"GET /large HTTP/1.1\r\nhost: localhost\r\n\r\n")
            .await
            .unwrap();
        stuck.readable().await.unwrap();
        // There is only room for one connection, so this one has to wait for the end of the
        // other.
        let mut next = TcpStream::connect(address).await.unwrap();
        next.write_all(REQUEST).await.unwrap();
        read_hello(&mut next).await;
    }
}
