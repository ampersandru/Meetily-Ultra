#include <jni.h>
#include <transcribe.h>
#include <transcribe/diarize.h>
#include <transcribe/nemotron3_diar.h>
#include <sstream>
struct Diarizer { transcribe_model* model=nullptr; transcribe_diarize_session* session=nullptr; };
static void fail(JNIEnv* e,transcribe_status status){e->ThrowNew(e->FindClass("java/lang/IllegalStateException"),transcribe_status_string(status));}
extern "C" JNIEXPORT jlong JNICALL Java_com_ampersandru_meetily_mobile_NemotronNative_open(JNIEnv* e,jobject,jstring path,jboolean live,jboolean fast){
 auto state=new Diarizer;
 const char* file=e->GetStringUTFChars(path,0);
 auto status=transcribe_init_backends_default();
 transcribe_model_load_params load;transcribe_model_load_params_init(&load);load.backend=TRANSCRIBE_BACKEND_CPU;
 if(status==TRANSCRIBE_OK)status=transcribe_model_load_file(file,&load,&state->model);
 e->ReleaseStringUTFChars(path,file);
 transcribe_diarize_session_params params;transcribe_diarize_session_params_init(&params);params.n_threads=2;
 if(status==TRANSCRIBE_OK)status=transcribe_diarize_session_init(state->model,&params,&state->session);
 transcribe_nemotron3_diar_diarize_ext family;transcribe_nemotron3_diar_diarize_ext_init(&family);
 family.preset=fast?TRANSCRIBE_NEMOTRON3_DIAR_PRESET_LOW_LATENCY:TRANSCRIBE_NEMOTRON3_DIAR_PRESET_VERY_HIGH_LATENCY;
 transcribe_diarize_params run;transcribe_diarize_params_init(&run);run.family=&family.ext;
 if(status==TRANSCRIBE_OK)status=transcribe_diarize_stream_begin(state->session,live?&run:nullptr);
 if(status!=TRANSCRIBE_OK){transcribe_diarize_session_free(state->session);transcribe_model_free(state->model);delete state;fail(e,status);return 0;}
 return reinterpret_cast<jlong>(state);
}
extern "C" JNIEXPORT void JNICALL Java_com_ampersandru_meetily_mobile_NemotronNative_feed(JNIEnv* e,jobject,jlong handle,jfloatArray pcm){
 auto state=reinterpret_cast<Diarizer*>(handle);
 auto samples=e->GetFloatArrayElements(pcm,0);
 auto status=transcribe_diarize_stream_feed(state->session,samples,e->GetArrayLength(pcm));
 e->ReleaseFloatArrayElements(pcm,samples,JNI_ABORT);
 if(status!=TRANSCRIBE_OK)fail(e,status);
}
static jstring snapshot(JNIEnv* e,Diarizer* state){
 transcribe_status status=TRANSCRIBE_OK;
 std::ostringstream out;out<<'[';
 int count=transcribe_diarize_n_segments(state->session);
 if(count>20000){e->ThrowNew(e->FindClass("java/lang/IllegalStateException"),"Speaker timeline exceeds the mobile limit");return nullptr;}
 for(int i=0;i<count;++i){
  transcribe_speaker_segment segment;transcribe_speaker_segment_init(&segment);
  status=transcribe_diarize_get_segment(state->session,i,&segment);
  if(status!=TRANSCRIBE_OK){fail(e,status);return nullptr;}
  if(i)out<<',';
  out<<"{\"start\":"<<segment.t0_ms/1000.0<<",\"end\":"<<segment.t1_ms/1000.0<<",\"speaker\":"<<segment.speaker_id<<'}';
 }
 out<<']';return e->NewStringUTF(out.str().c_str());
}
extern "C" JNIEXPORT jstring JNICALL Java_com_ampersandru_meetily_mobile_NemotronNative_snapshot(JNIEnv* e,jobject,jlong handle){
 return snapshot(e,reinterpret_cast<Diarizer*>(handle));
}
extern "C" JNIEXPORT jstring JNICALL Java_com_ampersandru_meetily_mobile_NemotronNative_finish(JNIEnv* e,jobject,jlong handle){
 auto state=reinterpret_cast<Diarizer*>(handle);auto status=transcribe_diarize_stream_flush(state->session);
 if(status!=TRANSCRIBE_OK){fail(e,status);return nullptr;}return snapshot(e,state);
}
extern "C" JNIEXPORT void JNICALL Java_com_ampersandru_meetily_mobile_NemotronNative_close(JNIEnv*,jobject,jlong handle){
 auto state=reinterpret_cast<Diarizer*>(handle);
 if(state){transcribe_diarize_session_free(state->session);transcribe_model_free(state->model);delete state;}
}
