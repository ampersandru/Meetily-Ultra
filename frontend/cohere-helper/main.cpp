#include <transcribe.h>
#include <iostream>
#include <sstream>
#include <string>
#include <vector>
#include <cmath>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

static std::string quote(const char *s) {
    std::ostringstream o; o << '"';
    for (const unsigned char *p = reinterpret_cast<const unsigned char *>(s ? s : ""); *p; ++p) {
        if (*p == '"' || *p == '\\') o << '\\' << *p;
        else if (*p < 32) { const char *hex = "0123456789abcdef"; o << "\\u00" << hex[*p >> 4] << hex[*p & 15]; }
        else o << *p;
    }
    o << '"'; return o.str();
}
static void error(transcribe_status s) {
    std::cout << "{\"error\":" << quote(transcribe_status_string(s)) << "}\n" << std::flush;
}
int main(int argc, char **argv) {
#ifdef _WIN32
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
#endif
    if (argc == 2 && std::string(argv[1]) == "--version") {
        std::cout << "Meetily Cohere helper protocol 1; transcribe.cpp fcdf11ce393741db1bf7a84c9d3b6d74c6684866\n"; return 0;
    }
    if (argc != 2) return 2;
    transcribe_session *session = nullptr;
    auto status = transcribe_init_backends_default();
    if (status == TRANSCRIBE_OK) status = transcribe_open(argv[1], nullptr, nullptr, &session);
    if (status != TRANSCRIBE_OK) { error(status); return 1; }
    std::cout << "{\"ready\":1}\n" << std::flush;
    // Each request is an ASCII header followed by exactly count little-endian
    // float32 samples, 16 kHz mono. No recordings or temporary WAVs are written.
    std::string header;
    while (std::getline(std::cin, header)) {
        std::istringstream h(header); std::string language; int words = 0, count = 0;
        if (header.size() > 100 || !(h >> language >> words >> count) || count < 1 || count > 30 * 16000) break;
        std::vector<float> pcm(count);
        if (!std::cin.read(reinterpret_cast<char *>(pcm.data()), count * sizeof(float))) break;
        bool finite = true; for (float v : pcm) if (!std::isfinite(v)) finite = false;
        if (!finite) { error(TRANSCRIBE_ERR_INVALID_ARG); continue; }
        transcribe_run_params params; transcribe_run_params_init(&params);
        params.language = language == "auto" ? nullptr : language.c_str();
        params.timestamps = words ? TRANSCRIBE_TIMESTAMPS_WORD : TRANSCRIBE_TIMESTAMPS_NONE;
        status = transcribe_run(session, pcm.data(), count, &params);
        if (status != TRANSCRIBE_OK) { error(status); continue; }
        if (transcribe_was_truncated(session)) { std::cout << "{\"error\":\"Cohere output truncated; shorten speech chunks\"}\n" << std::flush; continue; }
        std::cout << "{\"backend\":" << quote(transcribe_model_backend(transcribe_get_model(session)))
                  << ",\"text\":" << quote(transcribe_full_text(session)) << ",\"words\":[";
        for (int i = 0; words && i < transcribe_n_words(session); ++i) {
            transcribe_word word; transcribe_word_init(&word);
            status = transcribe_get_word(session, i, &word);
            if (status != TRANSCRIBE_OK) { transcribe_close(session); return 1; }
            if (i) std::cout << ',';
            std::cout << "{\"text\":" << quote(word.text) << ",\"start\":" << word.t0_ms << ",\"end\":" << word.t1_ms << '}';
        }
        std::cout << "]}\n" << std::flush;
    }
    transcribe_close(session); return 0;
}
