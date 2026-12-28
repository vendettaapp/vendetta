package android.graphics;

import java.util.ArrayList;
import java.util.Arrays;

/** Draws bitmaps onto a bitmap, which extensions use to assemble pages that a site split into tiles. Text and shapes aren't supported. */
public class Canvas {
    private final Bitmap target;
    private Matrix matrix = new Matrix();
    /** The left, top, right and bottom edges of the clip, in pixels of the target. */
    private int[] clip;
    private record State(Matrix matrix, int[] clip) {}
    private final ArrayList<State> savedStates = new ArrayList<>();

    public Canvas(Bitmap bitmap) {
        target = bitmap;
        clip = new int[] {0, 0, bitmap.getWidth(), bitmap.getHeight()};
    }

    public int getWidth() { return target.getWidth(); }
    public int getHeight() { return target.getHeight(); }

    // Matrix and clip

    public int save() {
        savedStates.add(new State(new Matrix(matrix), clip.clone()));
        return savedStates.size();
    }
    public void restore() {
        if (savedStates.isEmpty()) throw new IllegalStateException("More restores than saves");
        State last = savedStates.removeLast();
        matrix = last.matrix;
        clip = last.clip;
    }
    public int getSaveCount() { return savedStates.size() + 1; }
    public void restoreToCount(int count) { while (savedStates.size() >= Math.max(count, 1)) restore(); }
    public void translate(float x, float y) { matrix.preTranslate(x, y); }
    public void scale(float x, float y) { matrix.preScale(x, y); }
    public final void scale(float x, float y, float px, float py) { matrix.preScale(x, y, px, py); }
    public void rotate(float degrees) { matrix.preRotate(degrees); }
    public final void rotate(float degrees, float px, float py) { matrix.preRotate(degrees, px, py); }
    public void concat(Matrix other) { matrix.preConcat(other); }
    public void setMatrix(Matrix other) { matrix = new Matrix(other); }

    public boolean clipRect(Rect rect) { return clipRect(rect.left, rect.top, rect.right, rect.bottom); }
    public boolean clipRect(RectF rect) { return clipRect(rect.left, rect.top, rect.right, rect.bottom); }
    public boolean clipRect(int left, int top, int right, int bottom) { return clipRect((float) left, (float) top, (float) right, (float) bottom); }
    public boolean clipRect(float left, float top, float right, float bottom) {
        clip = clippedBounds(left, top, right, bottom);
        return clip[0] < clip[2] && clip[1] < clip[3];
    }
    /** The pixels of a rectangle that are inside the clip, as left, top, right and bottom. */
    private int[] clippedBounds(float left, float top, float right, float bottom) {
        RectF box = new RectF(left, top, right, bottom);
        matrix.mapRect(box);
        return new int[] {Math.max(clip[0], Math.round(box.left)), Math.max(clip[1], Math.round(box.top)),
                          Math.min(clip[2], Math.round(box.right)), Math.min(clip[3], Math.round(box.bottom))};
    }
    public boolean getClipBounds(Rect bounds) {
        RectF box = new RectF(clip[0], clip[1], clip[2], clip[3]);
        Matrix inverse = new Matrix();
        if (matrix.invert(inverse)) inverse.mapRect(box);
        bounds.set((int) Math.floor(box.left), (int) Math.floor(box.top), (int) Math.ceil(box.right), (int) Math.ceil(box.bottom));
        return clip[0] < clip[2] && clip[1] < clip[3];
    }

    // Bitmaps

    public void drawBitmap(Bitmap source, float left, float top, Paint paint) {
        Matrix transform = new Matrix();
        transform.setTranslate(left, top);
        draw(source, 0, 0, source.getWidth(), source.getHeight(), transform, paint);
    }
    public void drawBitmap(Bitmap source, Matrix transform, Paint paint) {
        draw(source, 0, 0, source.getWidth(), source.getHeight(), new Matrix(transform), paint);
    }
    public void drawBitmap(Bitmap source, Rect from, Rect to, Paint paint) { drawBitmap(source, from, new RectF(to.left, to.top, to.right, to.bottom), paint); }
    public void drawBitmap(Bitmap source, Rect from, RectF to, Paint paint) {
        Rect part = from == null ? new Rect(0, 0, source.getWidth(), source.getHeight()) : from;
        int width = part.right - part.left, height = part.bottom - part.top;
        if (width <= 0 || height <= 0) return;
        Matrix transform = new Matrix();
        transform.setTranslate(-part.left, -part.top);
        transform.postScale((to.right - to.left) / width, (to.bottom - to.top) / height);
        transform.postTranslate(to.left, to.top);
        draw(source, Math.max(part.left, 0), Math.max(part.top, 0), Math.min(part.right, source.getWidth()), Math.min(part.bottom, source.getHeight()), transform, paint);
    }

    /** {@code transform} maps the source to the canvas. The matrix of the canvas is applied after it. */
    private void draw(Bitmap source, int left, int top, int right, int bottom, Matrix transform, Paint paint) {
        if (left >= right || top >= bottom) return;
        source.checkNotRecycled();
        target.checkNotRecycled();
        ColorFilter filter = paint == null ? null : paint.getColorFilter();
        int alpha = paint == null ? 255 : paint.getAlpha();
        int[] from = source.pixels;
        int stride = source.getWidth();
        boolean isOpaque = source.isOpaque;
        if (filter != null || alpha != 255 || source == target) {
            // Copies only the region that is drawn, because pages are assembled from many small tiles.
            Bitmap part = Bitmap.createBitmap(source, left, top, right - left, bottom - top);
            transform.preTranslate(left, top);
            from = part.pixels;
            stride = right -= left;
            bottom -= top;
            left = top = 0;
            if (filter != null) filter.apply(from);
            if (alpha != 255) for (int i = 0; i < from.length; i++) from[i] = scaleByAlpha(from[i], alpha);
            isOpaque &= filter == null && alpha == 255;
        }
        transform.postConcat(matrix);
        long x = Math.round(transform.e), y = Math.round(transform.f);
        if (transform.a == 1 && transform.d == 1 && transform.b == 0 && transform.c == 0 && Math.abs(transform.e - x) < 1e-3 && Math.abs(transform.f - y) < 1e-3) {
            drawTranslated(from, stride, isOpaque, left, top, right, bottom, (int) x, (int) y);
        } else {
            drawTransformed(from, stride, left, top, right, bottom, transform);
        }
    }

    /** Draws without scaling or rotation. Copies whole rows, because per-pixel loops are slow without a JIT. */
    private void drawTranslated(int[] from, int stride, boolean isOpaque, int left, int top, int right, int bottom, int x, int y) {
        left = Math.max(left, clip[0] - x);
        top = Math.max(top, clip[1] - y);
        int count = Math.min(right, clip[2] - x) - left;
        bottom = Math.min(bottom, clip[3] - y);
        if (count <= 0) return;
        int[] into = target.pixels;
        int width = target.getWidth();
        for (int row = top; row < bottom; row++) {
            int at = row * stride + left, to = (row + y) * width + left + x;
            if (isOpaque) {
                System.arraycopy(from, at, into, to, count);
            } else {
                for (int i = 0; i < count; i++) into[to + i] = blend(from[at + i], into[to + i]);
            }
        }
    }

    private void drawTransformed(int[] from, int stride, int left, int top, int right, int bottom, Matrix transform) {
        RectF box = new RectF(left, top, right, bottom);
        transform.mapRect(box);
        Matrix inverse = new Matrix();
        if (!transform.invert(inverse)) return;
        // Mirrored tiles and tiles rotated by multiples of 90° map pixel to pixel. Everything else is interpolated.
        boolean keepsPixels = Math.abs(Math.abs(transform.a * transform.d - transform.b * transform.c) - 1) < 1e-6 && (transform.b == 0 && transform.c == 0 || transform.a == 0 && transform.d == 0);
        int x0 = Math.max(clip[0], (int) Math.floor(box.left)), x1 = Math.min(clip[2], (int) Math.ceil(box.right));
        int y0 = Math.max(clip[1], (int) Math.floor(box.top)), y1 = Math.min(clip[3], (int) Math.ceil(box.bottom));
        int[] into = target.pixels;
        int width = target.getWidth();
        for (int y = y0; y < y1; y++) {
            double sx = inverse.a * (x0 + 0.5) + inverse.c * (y + 0.5) + inverse.e, sy = inverse.b * (x0 + 0.5) + inverse.d * (y + 0.5) + inverse.f;
            for (int x = x0, at = y * width + x0; x < x1; x++, at++, sx += inverse.a, sy += inverse.b) {
                if (sx < left || sy < top || sx >= right || sy >= bottom) continue;
                int pixel = keepsPixels ? from[(int) sy * stride + (int) sx] : sampleBilinear(from, stride, left, top, right - 1, bottom - 1, sx - 0.5, sy - 0.5);
                into[at] = blend(pixel, into[at]);
            }
        }
    }
    private static int sampleBilinear(int[] from, int stride, int left, int top, int right, int bottom, double x, double y) {
        int x0 = (int) Math.floor(x), y0 = (int) Math.floor(y);
        int fx = (int) ((x - x0) * 256), fy = (int) ((y - y0) * 256);
        int xa = Math.max(x0, left), xb = Math.min(x0 + 1, right), ya = Math.max(y0, top) * stride, yb = Math.min(y0 + 1, bottom) * stride;
        return interpolate(interpolate(from[ya + xa], from[ya + xb], fx), interpolate(from[yb + xa], from[yb + xb], fx), fy);
    }
    private static int interpolate(int p, int q, int part) {
        if (p == q) return p;
        int rest = 256 - part;
        int first = (p >>> 8 & 0xff00ff) * rest + (q >>> 8 & 0xff00ff) * part, second = (p & 0xff00ff) * rest + (q & 0xff00ff) * part;
        return first & 0xff00ff00 | second >>> 8 & 0xff00ff;
    }

    private static int blend(int top, int below) {
        int a = top >>> 24;
        return a == 255 ? top : a == 0 ? below : top + scaleByAlpha(below, 255 - a);
    }
    private static int scaleByAlpha(int pixel, int alpha) {
        // Calculates two channels at once, each divided by 255 with rounding.
        int first = (pixel >>> 8 & 0xff00ff) * alpha + 0x800080, second = (pixel & 0xff00ff) * alpha + 0x800080;
        return first + (first >>> 8 & 0xff00ff) & 0xff00ff00 | second + (second >>> 8 & 0xff00ff) >>> 8 & 0xff00ff;
    }

    // Solid colours

    public void drawColor(int color) { fill(clip, color); }
    public void drawARGB(int a, int r, int g, int b) { drawColor(a << 24 | r << 16 | g << 8 | b); }
    public void drawRGB(int r, int g, int b) { drawARGB(255, r, g, b); }
    public void drawPaint(Paint paint) { drawColor(paint.getColor()); }
    public void drawRect(Rect rect, Paint paint) { drawRect(rect.left, rect.top, rect.right, rect.bottom, paint); }
    public void drawRect(RectF rect, Paint paint) { drawRect(rect.left, rect.top, rect.right, rect.bottom, paint); }
    public void drawRect(float left, float top, float right, float bottom, Paint paint) {
        if (paint.getStyle() == Paint.Style.STROKE) throw unsupported();
        fill(clippedBounds(left, top, right, bottom), paint.getColor());
    }
    private void fill(int[] area, int color) {
        target.checkNotRecycled();
        if (area[0] >= area[2]) return;
        int pixel = Bitmap.premultiply(color), width = target.getWidth();
        for (int y = area[1]; y < area[3]; y++) {
            int from = y * width + area[0], to = y * width + area[2];
            if (pixel >>> 24 == 255) Arrays.fill(target.pixels, from, to, pixel);
            else for (int i = from; i < to; i++) target.pixels[i] = blend(pixel, target.pixels[i]);
        }
    }

    // Unsupported. These throw, because ignoring them would show pages with missing parts.

    private static UnsupportedOperationException unsupported() {
        return new UnsupportedOperationException("This page has text or shapes drawn by the source, which Vendetta can't do yet.");
    }
    public void drawText(String text, float x, float y, Paint paint) { throw unsupported(); }
    public void drawText(char[] text, int index, int count, float x, float y, Paint paint) { throw unsupported(); }
    public void drawText(String text, int start, int end, float x, float y, Paint paint) { throw unsupported(); }
    public void drawText(CharSequence text, int start, int end, float x, float y, Paint paint) { throw unsupported(); }
    public void drawPath(Path path, Paint paint) { throw unsupported(); }
    public void drawLine(float x1, float y1, float x2, float y2, Paint paint) { throw unsupported(); }
    public void drawCircle(float x, float y, float radius, Paint paint) { throw unsupported(); }
    public void drawRoundRect(RectF rect, float rx, float ry, Paint paint) { throw unsupported(); }
    public void drawRoundRect(float left, float top, float right, float bottom, float rx, float ry, Paint paint) { throw unsupported(); }
}
