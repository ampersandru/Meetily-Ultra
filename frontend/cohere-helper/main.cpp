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
extern "C" transcribe_status meetily_cohere_align(transcribe_session *, const float *, int, const char *, const char *);
static std::string result(transcribe_session * session, bool words, int batch=-1) {
    std::ostringstream out;
    out << "{\"backend\":" << quote(transcribe_model_backend(transcribe_get_model(session)))
        << ",\"text\":" << quote(batch<0 ? transcribe_full_text(session) : transcribe_batch_full_text(session,batch)) << ",\"words\":[";
    const int n=words ? (batch<0 ? transcribe_n_words(session) : transcribe_batch_n_words(session,batch)) : 0;
    for (int i=0;i<n;++i) {
        transcribe_word word; transcribe_word_init(&word);
        const auto st=batch<0 ? transcribe_get_word(session,i,&word) : transcribe_batch_get_word(session,batch,i,&word);
        if (st!=TRANSCRIBE_OK) return "{\"error\":\"Invalid word result\"}";
        if (i) out << ',';
        out << "{\"text\":" << quote(word.text) << ",\"start\":" << word.t0_ms << ",\"end\":" << word.t1_ms << '}';
    }
    out << "]}"; return out.str();
}
static bool read_pcm(int count, std::vector<float> & pcm) {
    if (count<320 || count>35*16000) return false;
    pcm.resize(count);
    if (!std::cin.read(reinterpret_cast<char *>(pcm.data()),count*sizeof(float))) return false;
    for (float v:pcm) if (!std::isfinite(v)) return false;
    return true;
}
int main(int argc, char **argv) {
#ifdef _WIN32
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
#endif
    if (argc == 2 && std::string(argv[1]) == "--version") {
        std::cout << "Meetily Cohere helper protocol 1; experiments 1; transcribe.cpp fcdf11ce393741db1bf7a84c9d3b6d74c6684866\n"; return 0;
    }
    if (argc != 2) return 2;
    transcribe_session *session = nullptr;
    auto status = transcribe_init_backends_default();
    if (status == TRANSCRIBE_OK) status = transcribe_open(argv[1], nullptr, nullptr, &session);
    if (status != TRANSCRIBE_OK) { error(status); return 1; }
    std::cout << "{\"ready\":1,\"experiments\":1}\n" << std::flush;
    // Legacy: language words count + PCM. Experimental requests are bounded:
    // batch language words n, then n count/PCM records; align language count
    // textBytes, followed by exact UTF-8 bytes and PCM (no temporary files).
    std::string header;
    while (std::getline(std::cin,header)) {
        if (header.size()>100) break;
        std::istringstream h(header); std::string kind,language; int words=0,count=0;
        if (!(h>>kind)) break;
        transcribe_run_params params; transcribe_run_params_init(&params);
        params.transcript_style=TRANSCRIBE_TRANSCRIPT_STYLE_VERBATIM;
        if (kind=="batch") {
            int n=0; if (!(h>>language>>words>>n) || n<1 || n>2 || (words!=0 && words!=1)) break;
            std::vector<std::vector<float>> audio(n); std::vector<int> sizes(n); std::vector<const float *> pointers;
            bool valid=true;
            for (int i=0;i<n;++i) {
                std::string line; if (!std::getline(std::cin,line) || line.size()>12) {valid=false;break;}
                std::istringstream row(line); if (!(row>>sizes[i]) || !read_pcm(sizes[i],audio[i])) {valid=false;break;}
                pointers.push_back(audio[i].data());
            }
            if (!valid) break;
            params.language=language=="auto" ? nullptr : language.c_str();
            params.timestamps=words ? TRANSCRIBE_TIMESTAMPS_WORD : TRANSCRIBE_TIMESTAMPS_NONE;
            status=transcribe_run_batch(session,pointers.data(),sizes.data(),n,&params);
            if (status!=TRANSCRIBE_OK) {error(status);continue;}
            std::cout << "{\"results\":[";
            for (int i=0;i<n;++i) {
                if (i) std::cout << ',';
                const auto st=transcribe_batch_status(session,i);
                if (st!=TRANSCRIBE_OK) std::cout << "{\"error\":" << quote(transcribe_status_string(st)) << '}';
                else std::cout << result(session,words,i);
            }
            std::cout << "]}\n" << std::flush; continue;
        }
        std::vector<float> pcm;
        if (kind=="align") {
            int bytes=0;
            if (!(h>>language>>count>>bytes) || bytes<1 || bytes>65536) break;
            std::string text(bytes,'\0');
            if (!std::cin.read(text.data(),bytes) || !read_pcm(count,pcm)) break;
            status=meetily_cohere_align(session,pcm.data(),count,language=="auto" ? nullptr : language.c_str(),text.c_str());
            words=1;
        } else {
            language=kind;
            if (!(h>>words>>count) || (words!=0 && words!=1) || !read_pcm(count,pcm)) break;
            params.language=language=="auto" ? nullptr : language.c_str();
            params.timestamps=words ? TRANSCRIBE_TIMESTAMPS_WORD : TRANSCRIBE_TIMESTAMPS_NONE;
            status=transcribe_run(session,pcm.data(),count,&params);
        }
        if (status!=TRANSCRIBE_OK) {error(status);continue;}
        if (transcribe_was_truncated(session)) {std::cout << "{\"error\":\"Cohere output truncated; shorten speech chunks\"}\n" << std::flush;continue;}
        std::cout << result(session,words) << '\n' << std::flush;
    }
    transcribe_close(session); return 0;
}
