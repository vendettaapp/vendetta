package android.graphics;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.util.Arrays;
import vendetta.Pictures;

public class BitmapFactory {
    public static class Options {
        public boolean inMutable;
        public boolean inJustDecodeBounds;
        public boolean inPremultiplied = true;
        public boolean inScaled = true;
        public int inSampleSize;
        public Bitmap.Config inPreferredConfig = Bitmap.Config.ARGB_8888;
        public Bitmap inBitmap;
        public int outWidth;
        public int outHeight;
        public String outMimeType;
        public Bitmap.Config outConfig;
    }

    public static Bitmap decodeStream(InputStream stream) { return decodeStream(stream, null, null); }
    public static Bitmap decodeStream(InputStream stream, Rect padding, Options options) {
        if (stream == null) return null;
        try {
            return decode(stream.readAllBytes(), options);
        } catch (IOException e) {
            return null;
        }
    }
    public static Bitmap decodeByteArray(byte[] data, int offset, int length) { return decodeByteArray(data, offset, length, null); }
    public static Bitmap decodeByteArray(byte[] data, int offset, int length, Options options) {
        java.util.Objects.checkFromIndexSize(offset, length, data.length);
        return decode(offset == 0 && length == data.length ? data : Arrays.copyOfRange(data, offset, offset + length), options);
    }
    public static Bitmap decodeFile(String path) { return decodeFile(path, null); }
    public static Bitmap decodeFile(String path, Options options) {
        try {
            return decode(Files.readAllBytes(new File(path).toPath()), options);
        } catch (IOException e) {
            return null;
        }
    }

    private static Bitmap decode(byte[] data, Options options) {
        long size = Pictures.size(data);
        int width = size == 0 ? -1 : (int) (size >>> 32), height = size == 0 ? -1 : (int) size;
        boolean isBoundsOnly = options != null && options.inJustDecodeBounds;
        // Decoded directly to the smaller size, so that a large image never needs memory for all its pixels.
        // Like Android, this rounds the sample size down to a power of two.
        int sampleSize = options == null || isBoundsOnly || size == 0 ? 1 : Integer.highestOneBit(Math.max(options.inSampleSize, 1));
        if (sampleSize > 1) {
            width = Math.max(width / sampleSize, 1);
            height = Math.max(height / sampleSize, 1);
        }
        if (options != null) {
            options.outWidth = width;
            options.outHeight = height;
        }
        if (isBoundsOnly || size == 0) return null;
        int[] pixels = new int[Math.multiplyExact(width, height)];
        int result = Pictures.decode(data, pixels, width, height);
        if (result == Pictures.FAILED) return null;
        return new Bitmap(width, height, options == null ? null : options.inPreferredConfig, pixels, result == Pictures.OPAQUE);
    }
}
