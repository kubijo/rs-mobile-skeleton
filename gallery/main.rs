fn main() -> gallery::eframe::Result {
    gallery::launch!(|_| {}, gallery::Settings::new(gallery::Renderer::Wgpu))
}
