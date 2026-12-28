package android.graphics;

import java.io.IOException;
import java.io.OutputStream;
import java.io.UncheckedIOException;
import java.nio.Buffer;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.IntBuffer;
import java.util.Arrays;
import vendetta.Pictures;

/** Android's bitmap without AWT. Every config is stored with 32 bits per pixel. */
public final class Bitmap {
    public enum CompressFormat { JPEG, PNG, WEBP, WEBP_LOSSY, WEBP_LOSSLESS }
    public enum Config { ALPHA_8, RGB_565, ARGB_4444, ARGB_8888, RGBA_F16, HARDWARE, RGBA_1010102 }

    private final int width;
    private final int height;
    private final Config config;
    /** ARGB, premultiplied by alpha. */
    int[] pixels;
    /** Whether every pixel is known to be opaque, which makes copying much faster. */
    boolean isOpaque;

    Bitmap(int width, int height, Config config, int[] pixels, boolean isOpaque) {
        this.width = width;
        this.height = height;
        this.config = config == null ? Config.ARGB_8888 : config;
        this.pixels = pixels;
        this.isOpaque = isOpaque;
    }

    // Creation

    public static Bitmap createBitmap(int width, int height, Config config) {
        if (width <= 0 || height <= 0) throw new IllegalArgumentException("width and height must be > 0");
        Bitmap bitmap = new Bitmap(width, height, config, new int[Math.multiplyExact(width, height)], false);
        if (config == Config.RGB_565) bitmap.eraseColor(0xff000000);
        return bitmap;
    }
    public static Bitmap createBitmap(int width, int height, Config config, boolean hasAlpha) {
        Bitmap bitmap = createBitmap(width, height, config);
        if (!hasAlpha) bitmap.eraseColor(0xff000000);
        return bitmap;
    }
    public static Bitmap createBitmap(int[] colors, int width, int height, Config config) {
        return createBitmap(colors, 0, width, width, height, config);
    }
    public static Bitmap createBitmap(int[] colors, int offset, int stride, int width, int height, Config config) {
        Bitmap bitmap = createBitmap(width, height, config);
        bitmap.setPixels(colors, offset, stride, 0, 0, width, height);
        return bitmap;
    }
    public static Bitmap createBitmap(Bitmap source) { return createBitmap(source, 0, 0, source.width, source.height); }
    public static Bitmap createBitmap(Bitmap source, int x, int y, int width, int height) {
        source.checkRegion(x, y, width, height);
        Bitmap bitmap = createBitmap(width, height, source.config);
        for (int row = 0; row < height; row++) {
            System.arraycopy(source.pixels, (y + row) * source.width + x, bitmap.pixels, row * width, width);
        }
        bitmap.isOpaque = source.isOpaque;
        return bitmap;
    }
    public static Bitmap createBitmap(Bitmap source, int x, int y, int width, int height, Matrix matrix, boolean filter) {
        Bitmap region = createBitmap(source, x, y, width, height);
        if (matrix == null || matrix.isIdentity()) return region;
        RectF bounds = new RectF(0, 0, width, height);
        matrix.mapRect(bounds);
        Bitmap bitmap = createBitmap(Math.max(Math.round(bounds.width()), 1), Math.max(Math.round(bounds.height()), 1), source.config);
        Canvas canvas = new Canvas(bitmap);
        canvas.translate(-bounds.left, -bounds.top);
        canvas.drawBitmap(region, matrix, null);
        return bitmap;
    }
    public static Bitmap createScaledBitmap(Bitmap source, int width, int height, boolean filter) {
        source.checkNotRecycled();
        if (width == source.width && height == source.height) return source;
        Bitmap bitmap = createBitmap(width, height, source.config);
        new Canvas(bitmap).drawBitmap(source, null, new Rect(0, 0, width, height), null);
        bitmap.isOpaque = source.isOpaque;
        return bitmap;
    }
    public Bitmap copy(Config config, boolean isMutable) {
        checkNotRecycled();
        return new Bitmap(width, height, config, pixels.clone(), isOpaque);
    }

    // Properties

    public int getWidth() { return width; }
    public int getHeight() { return height; }
    public Config getConfig() { return config; }
    public boolean isMutable() { return true; }
    public boolean hasAlpha() { return !isOpaque; }
    public void setHasAlpha(boolean hasAlpha) {}
    public void setPremultiplied(boolean isPremultiplied) {}
    public boolean isPremultiplied() { return true; }
    /** The size in buffers, which differs from the size in memory for {@code RGBA_F16}. */
    public int getRowBytes() { return width * (config == Config.RGBA_F16 ? 8 : 4); }
    public int getByteCount() { return getRowBytes() * height; }
    public int getAllocationByteCount() { return getByteCount(); }
    public int getDensity() { return 160; }
    public void setDensity(int density) {}
    public boolean isRecycled() { return pixels == null; }
    /** Frees the memory immediately, which matters when several large pages are open. */
    public void recycle() { pixels = null; }

    // Pixels

    public int getPixel(int x, int y) {
        checkRegion(x, y, 1, 1);
        return unpremultiply(pixels[y * width + x]);
    }
    public void setPixel(int x, int y, int color) {
        checkRegion(x, y, 1, 1);
        pixels[y * width + x] = premultiply(color);
        if (color >>> 24 != 255) isOpaque = false;
    }
    public void getPixels(int[] target, int offset, int stride, int x, int y, int width, int height) {
        checkRegion(x, y, width, height);
        for (int row = 0; row < height; row++) {
            int from = (y + row) * this.width + x, to = offset + row * stride;
            System.arraycopy(pixels, from, target, to, width);
            if (!isOpaque) {
                for (int i = to; i < to + width; i++) if (target[i] >>> 24 != 255) target[i] = unpremultiply(target[i]);
            }
        }
    }
    public void setPixels(int[] colors, int offset, int stride, int x, int y, int width, int height) {
        checkRegion(x, y, width, height);
        int combined = -1;
        for (int row = 0; row < height; row++) {
            int from = offset + row * stride, to = (y + row) * this.width + x;
            System.arraycopy(colors, from, pixels, to, width);
            for (int i = to; i < to + width; i++) {
                int color = pixels[i];
                combined &= color;
                if (color >>> 24 != 255) pixels[i] = premultiply(color);
            }
        }
        boolean isEntireBitmap = width == this.width && height == this.height;
        isOpaque = combined >>> 24 == 255 && (isOpaque || isEntireBitmap);
    }
    public void eraseColor(int color) {
        checkNotRecycled();
        Arrays.fill(pixels, premultiply(color));
        isOpaque = color >>> 24 == 255;
    }
    /** Buffers have the bytes in Android's order: red, green, blue, alpha. */
    public void copyPixelsFromBuffer(Buffer source) {
        checkNotRecycled();
        // Checked before any pixel is overwritten.
        if (source.remaining() < (source instanceof IntBuffer ? pixels.length : getByteCount())) throw new RuntimeException("Buffer not large enough for pixels");
        int combined = -1;
        if (source instanceof ByteBuffer bytes) {
            ByteBuffer input = bytes.slice().order(config == Config.RGBA_F16 ? ByteOrder.nativeOrder() : ByteOrder.BIG_ENDIAN);
            for (int i = 0; i < pixels.length; i++) {
                if (config == Config.RGBA_F16) {
                    int r = readHalfFloat(input), g = readHalfFloat(input), b = readHalfFloat(input), a = readHalfFloat(input);
                    pixels[i] = a << 24 | r << 16 | g << 8 | b;
                } else {
                    pixels[i] = Integer.rotateRight(input.getInt(), 8);
                }
                combined &= pixels[i];
            }
            bytes.position(bytes.position() + input.position());
        } else if (source instanceof IntBuffer ints) {
            for (int i = 0; i < pixels.length; i++) {
                pixels[i] = Integer.rotateRight(Integer.reverseBytes(ints.get()), 8);
                combined &= pixels[i];
            }
        } else {
            throw new UnsupportedOperationException("This kind of buffer can't become a picture.");
        }
        isOpaque = combined >>> 24 == 255;
    }
    private static int readHalfFloat(ByteBuffer input) {
        return Math.clamp(Math.round(Float.float16ToFloat(input.getShort()) * 255f), 0, 255);
    }
    public void copyPixelsToBuffer(Buffer target) {
        checkNotRecycled();
        if (target.remaining() < (target instanceof IntBuffer ? pixels.length : getByteCount())) throw new RuntimeException("Buffer not large enough for pixels");
        if (target instanceof ByteBuffer bytes) {
            boolean isHalfFloat = config == Config.RGBA_F16;
            ByteBuffer output = bytes.slice().order(isHalfFloat ? ByteOrder.nativeOrder() : ByteOrder.BIG_ENDIAN);
            for (int pixel : pixels) {
                if (!isHalfFloat) output.putInt(Integer.rotateLeft(pixel, 8));
                else for (int shift : new int[] {16, 8, 0, 24}) output.putShort(Float.floatToFloat16((pixel >>> shift & 255) / 255f));
            }
            bytes.position(bytes.position() + output.position());
        } else if (target instanceof IntBuffer ints) {
            for (int pixel : pixels) ints.put(Integer.reverseBytes(Integer.rotateLeft(pixel, 8)));
        } else {
            throw new UnsupportedOperationException("Pixels can't go into this kind of buffer.");
        }
    }

    void checkNotRecycled() {
        if (pixels == null) throw new IllegalStateException("This picture was recycled.");
    }
    private void checkRegion(int x, int y, int width, int height) {
        checkNotRecycled();
        // Written without additions, which could overflow.
        if (x < 0 || y < 0 || width < 0 || height < 0 || x > this.width - width || y > this.height - height) {
            throw new IllegalArgumentException("That part is outside of the picture.");
        }
    }

    /**
     * The app can only encode JPEG and PNG. It detects the format of an image from its content, so JPEG replaces WebP,
     * and PNG replaces it when the image has translucent pixels.
     */
    public boolean compress(CompressFormat format, int quality, OutputStream stream) {
        if (quality < 0 || quality > 100) throw new IllegalArgumentException("quality must be 0..100");
        checkNotRecycled();
        boolean png = format == CompressFormat.PNG || format == CompressFormat.WEBP_LOSSLESS || format != CompressFormat.JPEG && hasTranslucentPixels();
        byte[] encoded = Pictures.encode(pixels, width, height, png, quality);
        if (encoded == null) return false;
        try {
            stream.write(encoded);
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
        return true;
    }

    private boolean hasTranslucentPixels() {
        if (isOpaque) return false;
        for (int pixel : pixels) if (pixel >>> 24 != 255) return true;
        // Cached, because pages assembled from tiles are opaque without being marked as such.
        isOpaque = true;
        return false;
    }

    // Colours

    static int premultiply(int color) {
        int a = color >>> 24;
        if (a == 255) return color;
        if (a == 0) return 0;
        int r = ((color >> 16 & 255) * a + 127) / 255, g = ((color >> 8 & 255) * a + 127) / 255, b = ((color & 255) * a + 127) / 255;
        return a << 24 | r << 16 | g << 8 | b;
    }
    static int unpremultiply(int pixel) {
        int a = pixel >>> 24;
        if (a == 255 || a == 0) return pixel;
        int half = a / 2;
        int r = Math.min(((pixel >> 16 & 255) * 255 + half) / a, 255);
        int g = Math.min(((pixel >> 8 & 255) * 255 + half) / a, 255);
        int b = Math.min(((pixel & 255) * 255 + half) / a, 255);
        return a << 24 | r << 16 | g << 8 | b;
    }
}
