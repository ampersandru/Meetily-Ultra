// llama-ext.h is a pinned C++ staging API. This C ABI bridge avoids relying on
// compiler-specific C++ symbol mangling in the Rust bindings. The declaration
// matches ec278961's llama-ext.h and owns no model or output memory.
#include <cstdint>
struct llama_model;
std::uint32_t llama_model_get_tok_embd_rows(const llama_model *, const std::int32_t *, std::uint32_t, float *);
extern "C" std::uint32_t meetily_model_get_token_embedding_rows(const llama_model * model, const std::int32_t * tokens, std::uint32_t count, float * output) {
    return llama_model_get_tok_embd_rows(model, tokens, count, output);
}
