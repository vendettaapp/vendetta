// What the files of this folder share.
#pragma once
#include "../../../runtime/out/include/jni.h"

/// This thread's way into Java. A thread that Java doesn't know yet is attached, and only then detached again.
/// What it made in Java and what was thrown are gone afterwards.
class Java {
public:
    explicit Java(JavaVM *vm) : vm(vm) {
        if (!vm) return;
        if (vm->GetEnv(reinterpret_cast<void **>(&env), JNI_VERSION_10) == JNI_OK) {
            isFramed = env->PushLocalFrame(16) == JNI_OK;
            if (!isFramed) env->ExceptionClear();
        } else {
            // As a daemon, so that Java never waits for this thread.
            isAttached = vm->AttachCurrentThreadAsDaemon(reinterpret_cast<void **>(&env), nullptr) == JNI_OK;
            if (!isAttached) env = nullptr;
        }
    }
    Java(const Java &) = delete;
    ~Java() {
        if (!env) return;
        env->ExceptionClear();
        if (isFramed) env->PopLocalFrame(nullptr);
        if (isAttached) vm->DetachCurrentThread();
    }

    JNIEnv *env = nullptr;

private:
    JavaVM *vm;
    bool isAttached = false, isFramed = false;
};

/// Gives `vendetta.Pictures` its functions.
void add_pictures(JNIEnv *env);
