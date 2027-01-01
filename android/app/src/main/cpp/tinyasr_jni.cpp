#include <jni.h>
#include <string>
#include "tinyasr.h"
struct Engine { tinyasr_models* model; tinyasr_session* stream; };
static void fail(JNIEnv* e,const char* message){e->ThrowNew(e->FindClass("java/lang/IllegalStateException"),message);}
extern "C" JNIEXPORT jlong JNICALL Java_com_ampersandru_meetily_mobile_TinyAsr_open(JNIEnv* e,jobject,jstring model,jstring vad,jstring lang){
 const char* m=e->GetStringUTFChars(model,0);const char* v=e->GetStringUTFChars(vad,0);const char* l=e->GetStringUTFChars(lang,0);
 char error[512]={}; auto loaded=tinyasr_load_file(m,v,error,sizeof(error));
 e->ReleaseStringUTFChars(model,m);e->ReleaseStringUTFChars(vad,v);
 if(!loaded){e->ReleaseStringUTFChars(lang,l);fail(e,error);return 0;}
 tinyasr_set_threads(loaded,2);
 auto session=tinyasr_session_new(loaded,l,nullptr,4,0,error,sizeof(error));
 e->ReleaseStringUTFChars(lang,l);
 if(!session){tinyasr_free(loaded);fail(e,error);return 0;}
 return reinterpret_cast<jlong>(new Engine{loaded,session});
}
extern "C" JNIEXPORT jstring JNICALL Java_com_ampersandru_meetily_mobile_TinyAsr_push(JNIEnv* e,jobject,jlong handle,jfloatArray pcm){
 auto engine=reinterpret_cast<Engine*>(handle);if(!engine){fail(e,"Transcriber closed");return nullptr;}
 auto data=e->GetFloatArrayElements(pcm,nullptr);
 const char* events=tinyasr_session_push(engine->stream,data,e->GetArrayLength(pcm));
 std::string copy=events?events:"[]";e->ReleaseFloatArrayElements(pcm,data,JNI_ABORT);
 return e->NewStringUTF(copy.c_str());
}
extern "C" JNIEXPORT jstring JNICALL Java_com_ampersandru_meetily_mobile_TinyAsr_finish(JNIEnv* e,jobject,jlong handle){
 auto engine=reinterpret_cast<Engine*>(handle);const char* events=tinyasr_session_finish(engine->stream);
 return e->NewStringUTF(events?events:"[]");
}
extern "C" JNIEXPORT void JNICALL Java_com_ampersandru_meetily_mobile_TinyAsr_close(JNIEnv*,jobject,jlong handle){
 auto engine=reinterpret_cast<Engine*>(handle);if(engine){tinyasr_session_free(engine->stream);tinyasr_free(engine->model);delete engine;}
}
