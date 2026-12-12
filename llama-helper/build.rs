fn main() {
    println!("cargo:rerun-if-changed=src/image_embedding_bridge.cpp");
    cc::Build::new().cpp(true).std("c++17").file("src/image_embedding_bridge.cpp").compile("meetily_image_embedding_bridge");
}
