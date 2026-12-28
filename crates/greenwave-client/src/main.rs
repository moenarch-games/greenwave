fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    greenwave_client::run();
}
