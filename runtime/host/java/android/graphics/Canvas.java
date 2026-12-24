package android.graphics;

import java.util.ArrayList;
import java.util.Arrays;

/** Draws pictures onto pictures, which is how sites that cut their pages into tiles are put together again. No text. */
public class Canvas {
    private final Bitmap target;
    private Matrix matrix = new Matrix();
    /** Left, top, right and bottom of where drawing shows. */
    private int[] clip;
    private record State(Matrix matrix, int[] clip) {}
    private final ArrayList<State> saved = new ArrayList<>();

    public Canvas(Bitmap bitmap) {
        target = bitmap;
        clip = new int[] {0, 0, bitmap.getWidth(), bitmap.getHeight()};
    }

    public int getWidth() { return target.getWidth(); }
    public int getHeight() { return target.getHeight(); }

    // Where drawing goes

    public int save() {
        saved.add(new State(new Matrix(matrix), clip.clone()));
        return saved.size();
    }
    public void restore() {
        if (saved.isEmpty()) throw new IllegalStateException("More restores than saves");
        State last = saved.removeLast();
        matrix = last.matrix;
        clip = last.clip;
    }
    public int getSaveCount() { return saved.size() + 1; }
    public void restoreToCount(int count) { while (saved.size() >= Math.max(count, 1)) restore(); }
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
        clip = covered(left, top, right, bottom);
        return clip[0] < clip[2] && clip[1] < clip[3];
    }
    /** The pixels inside the clip that a rectangle covers. */
    private int[] covered(float left, float top, float right, float bottom) {
        RectF box = new RectF(left, top, right, bottom);
        matrix.mapRect(box);
        return new int[] {Math.max(clip[0], Math.round(box.left)), Math.max(clip[1], Math.round(box.top)),
                          Math.min(clip[2], Math.round(box.right)), Math.min(clip[3], Math.round(box.bottom))};
    }
    public boolean getClipBounds(Rect bounds) {
        RectF box = new RectF(clip[0], clip[1], clip[2], clip[3]);
        Matrix back = new Matrix();
        if (matrix.invert(back)) back.mapRect(box);
        bounds.set((int) Math.floor(box.left), (int) Math.floor(box.top), (int) Math.ceil(box.right), (int) Math.ceil(box.bottom));
        return clip[0] < clip[2] && clip[1] < clip[3];
    }

    // Pictures

    public void drawBitmap(Bitmap source, float left, float top, Paint paint) {
        Matrix place = new Matrix();
        place.setTranslate(left, top);
        draw(source, 0, 0, source.getWidth(), source.getHeight(), place, paint);
    }
    public void drawBitmap(Bitmap source, Matrix place, Paint paint) {
        draw(source, 0, 0, source.getWidth(), source.getHeight(), new Matrix(place), paint);
    }
    public void drawBitmap(Bitmap source, Rect from, Rect to, Paint paint) { drawBitmap(source, from, new RectF(to.left, to.top, to.right, to.bottom), paint); }
    public void drawBitmap(Bitmap source, Rect from, RectF to, Paint paint) {
        Rect part = from == null ? new Rect(0, 0, source.getWidth(), source.getHeight()) : from;
        int width = part.right - part.left, height = part.bottom - part.top;
        if (width <= 0 || height <= 0) return;
        Matrix place = new Matrix();
        place.setTranslate(-part.left, -part.top);
        place.postScale((to.right - to.left) / width, (to.bottom - to.top) / height);
        place.postTranslate(to.left, to.top);
        draw(source, Math.max(part.left, 0), Math.max(part.top, 0), Math.min(part.right, source.getWidth()), Math.min(part.bottom, source.getHeight()), place, paint);
    }

    /** {@code place} says where a point of the source goes before this canvas' own matrix. */
    private void draw(Bitmap source, int left, int top, int right, int bottom, Matrix place, Paint paint) {
        if (left >= right || top >= bottom) return;
        source.checkAlive();
        target.checkAlive();
        ColorFilter filter = paint == null ? null : paint.getColorFilter();
        int alpha = paint == null ? 255 : paint.getAlpha();
        int[] from = source.pixels;
        int stride = source.getWidth();
        boolean isOpaque = source.isOpaque;
        if (filter != null || alpha != 255 || source == target) {
            // Only the part that is drawn, because pages are put together from many small ones.
            Bitmap part = Bitmap.createBitmap(source, left, top, right - left, bottom - top);
            place.preTranslate(left, top);
            from = part.pixels;
            stride = right -= left;
            bottom -= top;
            left = top = 0;
            if (filter != null) filter.apply(from);
            if (alpha != 255) for (int i = 0; i < from.length; i++) from[i] = faded(from[i], alpha);
            isOpaque &= filter == null && alpha == 255;
        }
        place.postConcat(matrix);
        long x = Math.round(place.e), y = Math.round(place.f);
        if (place.a == 1 && place.d == 1 && place.b == 0 && place.c == 0 && Math.abs(place.e - x) < 1e-3 && Math.abs(place.f - y) < 1e-3) {
            copy(from, stride, isOpaque, left, top, right, bottom, (int) x, (int) y);
        } else {
            sample(from, stride, left, top, right, bottom, place);
        }
    }

    /** Whole rows at a time, because this runs without a compiler. */
    private void copy(int[] from, int stride, boolean isOpaque, int left, int top, int right, int bottom, int x, int y) {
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
                for (int i = 0; i < count; i++) into[to + i] = over(from[at + i], into[to + i]);
            }
        }
    }

    private void sample(int[] from, int stride, int left, int top, int right, int bottom, Matrix place) {
        RectF box = new RectF(left, top, right, bottom);
        place.mapRect(box);
        Matrix back = new Matrix();
        if (!place.invert(back)) return;
        // Mirrored and turned tiles keep their pixels; everything else is smoothed.
        boolean isExact = Math.abs(Math.abs(place.a * place.d - place.b * place.c) - 1) < 1e-6 && (place.b == 0 && place.c == 0 || place.a == 0 && place.d == 0);
        int x0 = Math.max(clip[0], (int) Math.floor(box.left)), x1 = Math.min(clip[2], (int) Math.ceil(box.right));
        int y0 = Math.max(clip[1], (int) Math.floor(box.top)), y1 = Math.min(clip[3], (int) Math.ceil(box.bottom));
        int[] into = target.pixels;
        int width = target.getWidth();
        for (int y = y0; y < y1; y++) {
            double sx = back.a * (x0 + 0.5) + back.c * (y + 0.5) + back.e, sy = back.b * (x0 + 0.5) + back.d * (y + 0.5) + back.f;
            for (int x = x0, at = y * width + x0; x < x1; x++, at++, sx += back.a, sy += back.b) {
                if (sx < left || sy < top || sx >= right || sy >= bottom) continue;
                int pixel = isExact ? from[(int) sy * stride + (int) sx] : smooth(from, stride, left, top, right - 1, bottom - 1, sx - 0.5, sy - 0.5);
                into[at] = over(pixel, into[at]);
            }
        }
    }
    private static int smooth(int[] from, int stride, int left, int top, int right, int bottom, double x, double y) {
        int x0 = (int) Math.floor(x), y0 = (int) Math.floor(y);
        int fx = (int) ((x - x0) * 256), fy = (int) ((y - y0) * 256);
        int xa = Math.max(x0, left), xb = Math.min(x0 + 1, right), ya = Math.max(y0, top) * stride, yb = Math.min(y0 + 1, bottom) * stride;
        return mixed(mixed(from[ya + xa], from[ya + xb], fx), mixed(from[yb + xa], from[yb + xb], fx), fy);
    }
    private static int mixed(int p, int q, int part) {
        if (p == q) return p;
        int rest = 256 - part;
        int first = (p >>> 8 & 0xff00ff) * rest + (q >>> 8 & 0xff00ff) * part, second = (p & 0xff00ff) * rest + (q & 0xff00ff) * part;
        return first & 0xff00ff00 | second >>> 8 & 0xff00ff;
    }

    private static int over(int top, int below) {
        int a = top >>> 24;
        return a == 255 ? top : a == 0 ? below : top + faded(below, 255 - a);
    }
    private static int faded(int pixel, int alpha) {
        // Two channels at a time, each divided by 255 with rounding.
        int first = (pixel >>> 8 & 0xff00ff) * alpha + 0x800080, second = (pixel & 0xff00ff) * alpha + 0x800080;
        return first + (first >>> 8 & 0xff00ff) & 0xff00ff00 | second + (second >>> 8 & 0xff00ff) >>> 8 & 0xff00ff;
    }

    // Areas of one colour

    public void drawColor(int color) { fill(clip, color); }
    public void drawARGB(int a, int r, int g, int b) { drawColor(a << 24 | r << 16 | g << 8 | b); }
    public void drawRGB(int r, int g, int b) { drawARGB(255, r, g, b); }
    public void drawPaint(Paint paint) { drawColor(paint.getColor()); }
    public void drawRect(Rect rect, Paint paint) { drawRect(rect.left, rect.top, rect.right, rect.bottom, paint); }
    public void drawRect(RectF rect, Paint paint) { drawRect(rect.left, rect.top, rect.right, rect.bottom, paint); }
    public void drawRect(float left, float top, float right, float bottom, Paint paint) {
        if (paint.getStyle() == Paint.Style.STROKE) throw unsupported();
        fill(covered(left, top, right, bottom), paint.getColor());
    }
    private void fill(int[] area, int color) {
        target.checkAlive();
        if (area[0] >= area[2]) return;
        int pixel = Bitmap.multiplied(color), width = target.getWidth();
        for (int y = area[1]; y < area[3]; y++) {
            int from = y * width + area[0], to = y * width + area[2];
            if (pixel >>> 24 == 255) Arrays.fill(target.pixels, from, to, pixel);
            else for (int i = from; i < to; i++) target.pixels[i] = over(pixel, target.pixels[i]);
        }
    }

    // What isn't there. Leaving it out silently would show pages with holes.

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
