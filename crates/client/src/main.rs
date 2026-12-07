fn main() {
    #[cfg(target_arch = "wasm32")]
    let mode = pixelplein_client::Mode::from_page();
    #[cfg(not(target_arch = "wasm32"))]
    let mode = pixelplein_client::Mode::from_args(std::env::args().skip(1));
    pixelplein_client::app(mode).run();
}
