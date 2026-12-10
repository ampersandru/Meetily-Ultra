// Compiled into a generated copy of the pinned family TU by CMake. Upstream
// source remains untouched. This narrow helper-only entry point uses the same
// encoder, CTC mapping and boundary-head routine as normal ASR, without decoding.
namespace transcribe::cohere_v2 {
extern "C" transcribe_status meetily_cohere_align(transcribe_session * base, const float * pcm,
                                                  int count, const char * language, const char * text) {
    if (!base || !base->model || base->model->arch != &arch || !pcm || count < 320 || count > 35*16000 || !text || !*text)
        return TRANSCRIBE_ERR_INVALID_ARG;
    auto * s=static_cast<CohereV2Session *>(base);
    auto * m=static_cast<CohereV2Model *>(base->model);
    s->clear_result();
    transcribe_run_params params; transcribe_run_params_init(&params);
    params.language=language; params.timestamps=TRANSCRIBE_TIMESTAMPS_WORD;
    RunConfig rc;
    auto status=make_run_config(s,m,&params,rc);
    if (status!=TRANSCRIBE_OK) return status;
    EncodeOptions options; options.heads=true;
    Encoded encoded;
    status=encode_piece(s,m,pcm,static_cast<size_t>(count),options,encoded);
    if (status!=TRANSCRIBE_OK) return status;
    PieceResult piece; piece.text=text; piece.n_mel_valid=encoded.n_mel_valid;
    align_piece(m,rc,encoded,false,piece);
    if (!piece.align_error.empty() || piece.words.empty()) return TRANSCRIBE_ERR_INVALID_ARG;
    assemble_result(m,rc,{piece},*s);
    return TRANSCRIBE_OK;
}
}
