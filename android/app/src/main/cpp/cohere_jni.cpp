#include <jni.h>
#include <transcribe.h>
#include <sstream>
#include <string>
static void fail(JNIEnv* e,const char* message){e->ThrowNew(e->FindClass("java/lang/IllegalStateException"),message);}
static std::string quote(const char* text){
 std::ostringstream out;out<<'"';
 for(const unsigned char* p=(const unsigned char*)(text?text:"");*p;++p){
  if(*p=='"'||*p=='\\')out<<'\\'<<*p;
  else if(*p<32){const char* hex="0123456789abcdef";out<<"\\u00"<<hex[*p>>4]<<hex[*p&15];}
  else out<<*p;
 }out<<'"';return out.str();
}
extern "C" JNIEXPORT jlong JNICALL Java_com_ampersandru_meetily_mobile_CohereNative_open(JNIEnv* e,jobject,jstring path){
 const char* p=e->GetStringUTFChars(path,0);transcribe_session* session=nullptr;
 auto status=transcribe_init_backends_default();
 transcribe_session_params params;transcribe_session_params_init(&params);params.n_threads=2;
 if(status==TRANSCRIBE_OK)status=transcribe_open(p,nullptr,&params,&session);
 e->ReleaseStringUTFChars(path,p);
 if(status!=TRANSCRIBE_OK){fail(e,transcribe_status_string(status));return 0;}
 return reinterpret_cast<jlong>(session);
}
extern "C" JNIEXPORT jstring JNICALL Java_com_ampersandru_meetily_mobile_CohereNative_decode(JNIEnv* e,jobject,jlong handle,jfloatArray pcm,jstring language){
 auto session=reinterpret_cast<transcribe_session*>(handle);
 int n=e->GetArrayLength(pcm);if(!session||n<=0||n>16000*16){fail(e,"Invalid Cohere speech segment");return nullptr;}
 const char* lang=e->GetStringUTFChars(language,0);
 transcribe_run_params params;transcribe_run_params_init(&params);
 params.transcript_style=TRANSCRIBE_TRANSCRIPT_STYLE_VERBATIM;params.language=lang;params.timestamps=TRANSCRIBE_TIMESTAMPS_WORD;
 float* samples=e->GetFloatArrayElements(pcm,0);
 auto status=transcribe_run(session,samples,n,&params);
 e->ReleaseFloatArrayElements(pcm,samples,JNI_ABORT);e->ReleaseStringUTFChars(language,lang);
 if(status!=TRANSCRIBE_OK){fail(e,transcribe_status_string(status));return nullptr;}
 std::ostringstream out;out<<"{\"text\":"<<quote(transcribe_full_text(session))<<",\"words\":[";
 for(int i=0;i<transcribe_n_words(session);++i){
  transcribe_word word;transcribe_word_init(&word);
  if(transcribe_get_word(session,i,&word)!=TRANSCRIBE_OK){fail(e,"Cohere word timing failed");return nullptr;}
  if(i)out<<',';
  out<<"{\"text\":"<<quote(word.text)<<",\"start\":"<<word.t0_ms/1000.0<<",\"end\":"<<word.t1_ms/1000.0<<"}";
 }
 out<<"]}";
 // JNI NewStringUTF expects modified UTF-8, while model output is standard UTF-8.
 auto text=out.str();auto bytes=e->NewByteArray(static_cast<jsize>(text.size()));
 e->SetByteArrayRegion(bytes,0,static_cast<jsize>(text.size()),reinterpret_cast<const jbyte*>(text.data()));
 auto cls=e->FindClass("java/lang/String");auto ctor=e->GetMethodID(cls,"<init>","([BLjava/lang/String;)V");
 auto charset=e->NewStringUTF("UTF-8");auto result=static_cast<jstring>(e->NewObject(cls,ctor,bytes,charset));
 e->DeleteLocalRef(bytes);e->DeleteLocalRef(charset);e->DeleteLocalRef(cls);return result;
}
extern "C" JNIEXPORT void JNICALL Java_com_ampersandru_meetily_mobile_CohereNative_close(JNIEnv*,jobject,jlong handle){
 transcribe_session_free(reinterpret_cast<transcribe_session*>(handle));
}
