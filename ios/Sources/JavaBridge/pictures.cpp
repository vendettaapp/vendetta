#include "java.h"
#include <CoreGraphics/CoreGraphics.h>
#include <ImageIO/ImageIO.h>
#include <cstdlib>
#include <memory>

// `vendetta.Pictures`. Java's pixels are ARGB in whole numbers, which is what Core Graphics calls 32 bits, little-endian, alpha first.

namespace {
template <typename T> struct Owned {
    T value;
    explicit Owned(T value) : value(value) {}
    Owned(const Owned &) = delete;
    ~Owned() { if (value) CFRelease(value); }
    explicit operator bool() const { return value != nullptr; }
};

/// Whether the array has room for a picture of this size.
bool holds(JNIEnv *env, jintArray pixels, jint width, jint height) {
    return pixels && width > 0 && height > 0 && static_cast<int64_t>(width) * height <= env->GetArrayLength(pixels);
}

CGImageRef read(JNIEnv *env, jbyteArray data) {
    jsize length = data ? env->GetArrayLength(data) : 0;
    if (!length) return nullptr;
    Owned<CFMutableDataRef> copy(CFDataCreateMutable(nullptr, length));
    if (!copy) return nullptr;
    CFDataSetLength(copy.value, length);
    env->GetByteArrayRegion(data, 0, length, reinterpret_cast<jbyte *>(CFDataGetMutableBytePtr(copy.value)));
    Owned<CGImageSourceRef> source(CGImageSourceCreateWithData(copy.value, nullptr));
    return source ? CGImageSourceCreateImageAtIndex(source.value, 0, nullptr) : nullptr;
}

jlong picture_size(JNIEnv *env, jclass, jbyteArray data) {
    // Doesn't unpack anything yet.
    Owned<CGImageRef> image(read(env, data));
    if (!image) return 0;
    return static_cast<jlong>(CGImageGetWidth(image.value)) << 32 | static_cast<jlong>(CGImageGetHeight(image.value));
}

CGContextRef canvas(void *pixels, jint width, jint height, uint32_t alpha) {
    Owned<CGColorSpaceRef> colors(CGColorSpaceCreateWithName(kCGColorSpaceSRGB));
    return CGBitmapContextCreate(pixels, static_cast<size_t>(width), static_cast<size_t>(height), 8, static_cast<size_t>(width) * 4, colors.value, alpha | static_cast<uint32_t>(kCGBitmapByteOrder32Little));
}

struct Freed { void operator()(jint *pixels) const { free(pixels); } };
using Pixels = std::unique_ptr<jint, Freed>;

/// The answer is what `Pictures.decode` says: nothing, a picture with see-through parts, or one without.
jint picture_decode(JNIEnv *env, jclass, jbyteArray data, jintArray into, jint width, jint height) {
    if (!holds(env, into, width, height)) return 0;
    Owned<CGImageRef> image(read(env, data));
    size_t count = static_cast<size_t>(width) * static_cast<size_t>(height);
    Pixels pixels(image ? static_cast<jint *>(calloc(count, sizeof(jint))) : nullptr);
    if (!pixels) return 0;
    Owned<CGContextRef> context(canvas(pixels.get(), width, height, kCGImageAlphaPremultipliedFirst));
    if (!context) return 0;
    CGContextSetBlendMode(context.value, kCGBlendModeCopy);
    CGContextDrawImage(context.value, CGRectMake(0, 0, width, height), image.value);
    env->SetIntArrayRegion(into, 0, static_cast<jsize>(count), pixels.get());
    CGImageAlphaInfo alpha = CGImageGetAlphaInfo(image.value);
    return alpha == kCGImageAlphaNone || alpha == kCGImageAlphaNoneSkipFirst || alpha == kCGImageAlphaNoneSkipLast ? 2 : 1;
}

jbyteArray picture_encode(JNIEnv *env, jclass, jintArray from, jint width, jint height, jboolean png, jint quality) {
    if (!holds(env, from, width, height)) return nullptr;
    size_t count = static_cast<size_t>(width) * static_cast<size_t>(height);
    Pixels pixels(static_cast<jint *>(malloc(count * sizeof(jint))));
    if (!pixels) return nullptr;
    env->GetIntArrayRegion(from, 0, static_cast<jsize>(count), pixels.get());
    if (env->ExceptionCheck()) return nullptr;
    Owned<CGContextRef> context(canvas(pixels.get(), width, height, png ? kCGImageAlphaPremultipliedFirst : kCGImageAlphaNoneSkipFirst));
    Owned<CGImageRef> image(context ? CGBitmapContextCreateImage(context.value) : nullptr);
    Owned<CFMutableDataRef> made(CFDataCreateMutable(nullptr, 0));
    bool isDone = false;
    if (image && made) {
        Owned<CGImageDestinationRef> writer(CGImageDestinationCreateWithData(made.value, png ? CFSTR("public.png") : CFSTR("public.jpeg"), 1, nullptr));
        // The last few percent make files several times as large without a visible difference.
        double wanted = quality > 92 ? 0.92 : quality / 100.0;
        Owned<CFNumberRef> number(CFNumberCreate(nullptr, kCFNumberDoubleType, &wanted));
        const void *keys[] = {kCGImageDestinationLossyCompressionQuality}, *values[] = {number.value};
        Owned<CFDictionaryRef> options(CFDictionaryCreate(nullptr, keys, values, 1, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks));
        if (writer) {
            CGImageDestinationAddImage(writer.value, image.value, options.value);
            isDone = CGImageDestinationFinalize(writer.value);
        }
    }
    if (!isDone) return nullptr;
    auto length = static_cast<jsize>(CFDataGetLength(made.value));
    jbyteArray result = env->NewByteArray(length);
    if (result) env->SetByteArrayRegion(result, 0, length, reinterpret_cast<const jbyte *>(CFDataGetBytePtr(made.value)));
    return result;
}
}

void add_pictures(JNIEnv *env) {
    static char size[] = "nativeSize", size_type[] = "([B)J", decode[] = "nativeDecode", decode_type[] = "([B[III)I",
        encode[] = "nativeEncode", encode_type[] = "([IIIZI)[B";
    const JNINativeMethod methods[] = {
        {size, size_type, reinterpret_cast<void *>(picture_size)},
        {decode, decode_type, reinterpret_cast<void *>(picture_decode)},
        {encode, encode_type, reinterpret_cast<void *>(picture_encode)},
    };
    if (jclass pictures = env->FindClass("vendetta/Pictures")) env->RegisterNatives(pictures, methods, 3);
}
