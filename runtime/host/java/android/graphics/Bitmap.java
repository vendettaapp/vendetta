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

/** Android's picture in memory, without AWT. Every kind is kept as 32 bits a pixel. */
public final class Bitmap {
    public enum CompressFormat { JPEG, PNG, WEBP, WEBP_LOSSY, WEBP_LOSSLESS }
    public enum Config { ALPHA_8, RGB_565, ARGB_4444, ARGB_8888, RGBA_F16, HARDWARE, RGBA_1010102 }

    private final int width;
    private final int height;
    private final Config config;
    /** ARGB, colours multiplied by alpha. */
    int[] pixels;
    /** Whether that is known of every pixel; copying is much faster then. */
    boolean isOpaque;

    Bitmap(int width, int height, Config config, int[] pixels, boolean isOpaque) {
        this.width = width;
        this.height = height;
        this.config = config == null ? Config.ARGB_8888 : config;
        this.pixels = pixels;
        this.isOpaque = isOpaque;
    }

    // Making them

    public static Bitmap createBitmap(int width, int height, Config config) {
        if (width <= 0 || height <= 0) throw new IllegalArgumentException("width and height must be > 0");
        Bitmap made = new Bitmap(width, height, config, new int[Math.multiplyExact(width, height)], false);
        if (config == Config.RGB_565) made.eraseColor(0xff000000);
        return made;
    }
    public static Bitmap createBitmap(int width, int height, Config config, boolean hasAlpha) {
        Bitmap made = createBitmap(width, height, config);
        if (!hasAlpha) made.eraseColor(0xff000000);
        return made;
    }
    public static Bitmap createBitmap(int[] colors, int width, int height, Config config) {
        return createBitmap(colors, 0, width, width, height, config);
    }
    public static Bitmap createBitmap(int[] colors, int offset, int stride, int width, int height, Config config) {
        Bitmap made = createBitmap(width, height, config);
        made.setPixels(colors, offset, stride, 0, 0, width, height);
        return made;
    }
    public static Bitmap createBitmap(Bitmap source) { return createBitmap(source, 0, 0, source.width, source.height); }
    public static Bitmap createBitmap(Bitmap source, int x, int y, int width, int height) {
        source.check(x, y, width, height);
        Bitmap made = createBitmap(width, height, source.config);
        for (int row = 0; row < height; row++) {
            System.arraycopy(source.pixels, (y + row) * source.width + x, made.pixels, row * width, width);
        }
        made.isOpaque = source.isOpaque;
        return made;
    }
    public static Bitmap createBitmap(Bitmap source, int x, int y, int width, int height, Matrix matrix, boolean filter) {
        Bitmap part = createBitmap(source, x, y, width, height);
        if (matrix == null || matrix.isIdentity()) return part;
        RectF bounds = new RectF(0, 0, width, height);
        matrix.mapRect(bounds);
        Bitmap made = createBitmap(Math.max(Math.round(bounds.width()), 1), Math.max(Math.round(bounds.height()), 1), source.config);
        Canvas canvas = new Canvas(made);
        canvas.translate(-bounds.left, -bounds.top);
        canvas.drawBitmap(part, matrix, null);
        return made;
    }
    public static Bitmap createScaledBitmap(Bitmap source, int width, int height, boolean filter) {
        source.checkAlive();
        if (width == source.width && height == source.height) return source;
        Bitmap made = createBitmap(width, height, source.config);
        new Canvas(made).drawBitmap(source, null, new Rect(0, 0, width, height), null);
        made.isOpaque = source.isOpaque;
        return made;
    }
    public Bitmap copy(Config config, boolean isMutable) {
        checkAlive();
        return new Bitmap(width, height, config, pixels.clone(), isOpaque);
    }

    // What they are

    public int getWidth() { return width; }
    public int getHeight() { return height; }
    public Config getConfig() { return config; }
    public boolean isMutable() { return true; }
    public boolean hasAlpha() { return !isOpaque; }
    public void setHasAlpha(boolean hasAlpha) {}
    public void setPremultiplied(boolean isPremultiplied) {}
    public boolean isPremultiplied() { return true; }
    /** As the pixels go into and come out of buffers. */
    public int getRowBytes() { return width * (config == Config.RGBA_F16 ? 8 : 4); }
    public int getByteCount() { return getRowBytes() * height; }
    public int getAllocationByteCount() { return getByteCount(); }
    public int getDensity() { return 160; }
    public void setDensity(int density) {}
    public boolean isRecycled() { return pixels == null; }
    /** Lets go of the memory at once, which matters with several large pages at a time. */
    public void recycle() { pixels = null; }

    // Pixels

    public int getPixel(int x, int y) {
        check(x, y, 1, 1);
        return divided(pixels[y * width + x]);
    }
    public void setPixel(int x, int y, int color) {
        check(x, y, 1, 1);
        pixels[y * width + x] = multiplied(color);
        if (color >>> 24 != 255) isOpaque = false;
    }
    public void getPixels(int[] into, int offset, int stride, int x, int y, int width, int height) {
        check(x, y, width, height);
        for (int row = 0; row < height; row++) {
            int from = (y + row) * this.width + x, to = offset + row * stride;
            System.arraycopy(pixels, from, into, to, width);
            if (!isOpaque) {
                for (int i = to; i < to + width; i++) if (into[i] >>> 24 != 255) into[i] = divided(into[i]);
            }
        }
    }
    public void setPixels(int[] colors, int offset, int stride, int x, int y, int width, int height) {
        check(x, y, width, height);
        int all = -1;
        for (int row = 0; row < height; row++) {
            int from = offset + row * stride, to = (y + row) * this.width + x;
            System.arraycopy(colors, from, pixels, to, width);
            for (int i = to; i < to + width; i++) {
                int color = pixels[i];
                all &= color;
                if (color >>> 24 != 255) pixels[i] = multiplied(color);
            }
        }
        boolean isWhole = width == this.width && height == this.height;
        isOpaque = all >>> 24 == 255 && (isOpaque || isWhole);
    }
    public void eraseColor(int color) {
        checkAlive();
        Arrays.fill(pixels, multiplied(color));
        isOpaque = color >>> 24 == 255;
    }
    /** Android keeps bytes in the order red, green, blue, alpha. */
    public void copyPixelsFromBuffer(Buffer source) {
        checkAlive();
        // Before anything of the picture is overwritten.
        if (source.remaining() < (source instanceof IntBuffer ? pixels.length : getByteCount())) throw new RuntimeException("Buffer not large enough for pixels");
        int all = -1;
        if (source instanceof ByteBuffer bytes) {
            ByteBuffer input = bytes.slice().order(config == Config.RGBA_F16 ? ByteOrder.nativeOrder() : ByteOrder.BIG_ENDIAN);
            for (int i = 0; i < pixels.length; i++) {
                if (config == Config.RGBA_F16) {
                    int r = channel(input), g = channel(input), b = channel(input), a = channel(input);
                    pixels[i] = a << 24 | r << 16 | g << 8 | b;
                } else {
                    pixels[i] = Integer.rotateRight(input.getInt(), 8);
                }
                all &= pixels[i];
            }
            bytes.position(bytes.position() + input.position());
        } else if (source instanceof IntBuffer ints) {
            for (int i = 0; i < pixels.length; i++) {
                pixels[i] = Integer.rotateRight(Integer.reverseBytes(ints.get()), 8);
                all &= pixels[i];
            }
        } else {
            throw new UnsupportedOperationException("This kind of buffer can't become a picture.");
        }
        isOpaque = all >>> 24 == 255;
    }
    private static int channel(ByteBuffer input) {
        return Math.clamp(Math.round(Float.float16ToFloat(input.getShort()) * 255f), 0, 255);
    }
    public void copyPixelsToBuffer(Buffer into) {
        checkAlive();
        if (into.remaining() < (into instanceof IntBuffer ? pixels.length : getByteCount())) throw new RuntimeException("Buffer not large enough for pixels");
        if (into instanceof ByteBuffer bytes) {
            boolean isHalf = config == Config.RGBA_F16;
            ByteBuffer output = bytes.slice().order(isHalf ? ByteOrder.nativeOrder() : ByteOrder.BIG_ENDIAN);
            for (int pixel : pixels) {
                if (!isHalf) output.putInt(Integer.rotateLeft(pixel, 8));
                else for (int shift : new int[] {16, 8, 0, 24}) output.putShort(Float.floatToFloat16((pixel >>> shift & 255) / 255f));
            }
            bytes.position(bytes.position() + output.position());
        } else if (into instanceof IntBuffer ints) {
            for (int pixel : pixels) ints.put(Integer.reverseBytes(Integer.rotateLeft(pixel, 8)));
        } else {
            throw new UnsupportedOperationException("Pixels can't go into this kind of buffer.");
        }
    }

    void checkAlive() {
        if (pixels == null) throw new IllegalStateException("This picture was recycled.");
    }
    private void check(int x, int y, int width, int height) {
        checkAlive();
        // Without adding, which could go past the largest number.
        if (x < 0 || y < 0 || width < 0 || height < 0 || x > this.width - width || y > this.height - height) {
            throw new IllegalArgumentException("That part is outside of the picture.");
        }
    }

    /**
     * The phone writes JPEG and PNG. The app looks at what a picture is and not at what it is called, so JPEG will do
     * where a source wants WebP, unless something would be seen through it.
     */
    public boolean compress(CompressFormat format, int quality, OutputStream stream) {
        if (quality < 0 || quality > 100) throw new IllegalArgumentException("quality must be 0..100");
        checkAlive();
        boolean png = format == CompressFormat.PNG || format == CompressFormat.WEBP_LOSSLESS || format != CompressFormat.JPEG && isSeeThrough();
        byte[] made = Pictures.encode(pixels, width, height, png, quality);
        if (made == null) return false;
        try {
            stream.write(made);
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
        return true;
    }

    private boolean isSeeThrough() {
        if (isOpaque) return false;
        for (int pixel : pixels) if (pixel >>> 24 != 255) return true;
        // Worth remembering: pages put together from tiles are opaque without anyone having said so.
        isOpaque = true;
        return false;
    }

    // Colours

    static int multiplied(int color) {
        int a = color >>> 24;
        if (a == 255) return color;
        if (a == 0) return 0;
        int r = ((color >> 16 & 255) * a + 127) / 255, g = ((color >> 8 & 255) * a + 127) / 255, b = ((color & 255) * a + 127) / 255;
        return a << 24 | r << 16 | g << 8 | b;
    }
    static int divided(int pixel) {
        int a = pixel >>> 24;
        if (a == 255 || a == 0) return pixel;
        int half = a / 2;
        int r = Math.min(((pixel >> 16 & 255) * 255 + half) / a, 255), g = Math.min(((pixel >> 8 & 255) * 255 + half) / a, 255), b = Math.min(((pixel & 255) * 255 + half) / a, 255);
        return a << 24 | r << 16 | g << 8 | b;
    }
}
