package android.graphics;

public class ColorMatrixColorFilter extends ColorFilter {
    private final float[] matrix;

    public ColorMatrixColorFilter(ColorMatrix source) { this(source.getArray()); }
    public ColorMatrixColorFilter(float[] source) { matrix = source.clone(); }

    @Override
    void apply(int[] pixels) {
        for (int i = 0; i < pixels.length; i++) {
            int pixel = Bitmap.unpremultiply(pixels[i]);
            int a = pixel >>> 24, r = pixel >> 16 & 255, g = pixel >> 8 & 255, b = pixel & 255;
            pixels[i] = Bitmap.premultiply(channel(15, r, g, b, a) << 24 | channel(0, r, g, b, a) << 16 | channel(5, r, g, b, a) << 8 | channel(10, r, g, b, a));
        }
    }
    private int channel(int i, int r, int g, int b, int a) {
        return Math.clamp(Math.round(r * matrix[i] + g * matrix[i + 1] + b * matrix[i + 2] + a * matrix[i + 3] + matrix[i + 4]), 0, 255);
    }
}
