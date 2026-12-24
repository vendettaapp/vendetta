#include "include/java_bridge.h"
#include "java.h"
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

extern "C" void OpenJDKInitialize();

namespace {
// Set by `java_start`, which ends before anything else is asked.
JavaVM *vm;
jclass host;
jmethodID call;

/// What was thrown, if anything.
std::string thrown(JNIEnv *env) {
    jthrowable error = env->ExceptionOccurred();
    if (!error) return "";
    env->ExceptionClear();
    std::string text = "Java failed without saying why";
    jmethodID describe = env->GetMethodID(env->GetObjectClass(error), "toString", "()Ljava/lang/String;");
    auto message = describe ? static_cast<jstring>(env->CallObjectMethod(error, describe)) : nullptr;
    if (const char *chars = message && !env->ExceptionCheck() ? env->GetStringUTFChars(message, nullptr) : nullptr) {
        text = chars;
        env->ReleaseStringUTFChars(message, chars);
    }
    env->ExceptionClear();
    return text;
}

/// Text goes over as bytes, because JNI's own strings use an encoding that isn't quite UTF-8.
jbyteArray bytes(JNIEnv *env, const char *text) {
    auto length = static_cast<jsize>(strlen(text));
    jbyteArray array = env->NewByteArray(length);
    if (array) env->SetByteArrayRegion(array, 0, length, reinterpret_cast<const jbyte *>(text));
    return array;
}

// Web pages

void (*listener)(const char *);

void page_tell(JNIEnv *env, jclass, jbyteArray message) {
    jsize length = message ? env->GetArrayLength(message) : 0;
    if (!length || !listener) return;
    std::string text(static_cast<size_t>(length), 0);
    env->GetByteArrayRegion(message, 0, length, reinterpret_cast<jbyte *>(text.data()));
    listener(text.c_str());
}

void add_pages(JNIEnv *env) {
    static char tell[] = "tell", type[] = "([B)V";
    const JNINativeMethod method = {tell, type, reinterpret_cast<void *>(page_tell)};
    if (jclass pages = env->FindClass("vendetta/WebPages")) env->RegisterNatives(pages, &method, 1);
}

/// Everything after the machine itself. Each step can be done again when a later one failed.
void start_host(JNIEnv *env, const char *folder) {
    add_pictures(env);
    if (env->ExceptionCheck()) return;
    add_pages(env);
    if (env->ExceptionCheck()) return;
    jclass found = env->FindClass("vendetta/Host");
    jmethodID start = found ? env->GetStaticMethodID(found, "start", "(Ljava/lang/String;)V") : nullptr;
    jstring place = start ? env->NewStringUTF(folder) : nullptr;
    if (!place) return;
    env->CallStaticVoidMethod(found, start, place);
    if (env->ExceptionCheck()) return;
    jmethodID method = env->GetStaticMethodID(found, "call", "([B[B)[[B");
    if (!method) return;
    host = static_cast<jclass>(env->NewGlobalRef(found));
    call = method;
}
}

void java_listen(void (*heard)(const char *message)) { listener = heard; }

char *java_start(const char *const *options, int count, const char *folder) {
    if (call) return nullptr;
    if (!vm) {
        std::vector<JavaVMOption> list(count);
        for (int i = 0; i < count; i++) list[i].optionString = const_cast<char *>(options[i]);
        JavaVMInitArgs arguments = {JNI_VERSION_10, count, list.data(), JNI_FALSE};
        JavaVM *made = nullptr;
        JNIEnv *env = nullptr;
        static bool isInitialized = false;
        if (!isInitialized) OpenJDKInitialize();
        isInitialized = true;
        if (jint status = JNI_CreateJavaVM(&made, reinterpret_cast<void **>(&env), &arguments)) {
            return strdup(("Java didn't start (" + std::to_string(status) + ")").c_str());
        }
        vm = made;
        // The thread that makes the machine is attached to it for good otherwise.
        vm->DetachCurrentThread();
    }
    Java java(vm);
    if (!java.env) return strdup("Java took no more threads");
    start_host(java.env, folder);
    std::string error = thrown(java.env);
    if (!error.empty()) return strdup(error.c_str());
    return call ? nullptr : strdup("Java failed without saying why");
}

uint8_t *java_call(const char *request, const char *passes, size_t *length, bool *failed) {
    if (!call) return nullptr;
    Java java(vm);
    JNIEnv *env = java.env;
    if (!env) return nullptr;
    // Nothing may be asked of Java after something was thrown, so each step needs the one before.
    jbyteArray first = bytes(env, request);
    jbyteArray second = first ? bytes(env, passes) : nullptr;
    if (!second) return nullptr;
    auto answer = static_cast<jobjectArray>(env->CallStaticObjectMethod(host, call, first, second));
    if (env->ExceptionCheck() || !answer || env->GetArrayLength(answer) != 2) return nullptr;
    auto body = static_cast<jbyteArray>(env->GetObjectArrayElement(answer, 0));
    *failed = body != nullptr;
    if (!body) body = static_cast<jbyteArray>(env->GetObjectArrayElement(answer, 1));
    if (!body) return nullptr;
    jsize size = env->GetArrayLength(body);
    // Never of size zero, which may be null.
    auto result = static_cast<uint8_t *>(malloc(static_cast<size_t>(size) + 1));
    if (!result) return nullptr;
    env->GetByteArrayRegion(body, 0, size, reinterpret_cast<jbyte *>(result));
    *length = static_cast<size_t>(size);
    return result;
}
