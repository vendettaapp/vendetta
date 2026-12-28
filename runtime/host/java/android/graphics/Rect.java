package android.graphics;

import android.os.Parcel;
import android.os.Parcelable;
import java.util.regex.Pattern;

/** Android's complete class. The version in M-Extension-Server lacks most methods, and its copy constructor produces an empty rectangle. */
public final class Rect implements Parcelable {
    private static final Pattern FLATTENED = Pattern.compile("(-?\\d+) (-?\\d+) (-?\\d+) (-?\\d+)");

    public int left, top, right, bottom;

    public Rect() {}
    public Rect(int left, int top, int right, int bottom) { set(left, top, right, bottom); }
    public Rect(Rect other) { if (other != null) set(other); }

    public void set(int left, int top, int right, int bottom) {
        this.left = left;
        this.top = top;
        this.right = right;
        this.bottom = bottom;
    }
    public void set(Rect other) { set(other.left, other.top, other.right, other.bottom); }
    public void setEmpty() { set(0, 0, 0, 0); }

    public int width() { return right - left; }
    public int height() { return bottom - top; }
    public int getWidth() { return width(); }
    public int getHeight() { return height(); }
    public int centerX() { return left + right >> 1; }
    public int centerY() { return top + bottom >> 1; }
    public float exactCenterX() { return left * 0.5f + right * 0.5f; }
    public float exactCenterY() { return top * 0.5f + bottom * 0.5f; }
    public boolean isEmpty() { return left >= right || top >= bottom; }

    public void offset(int x, int y) { set(left + x, top + y, right + x, bottom + y); }
    public void offsetTo(int x, int y) { set(x, y, x + width(), y + height()); }
    public void inset(int x, int y) { set(left + x, top + y, right - x, bottom - y); }
    public void sort() { set(Math.min(left, right), Math.min(top, bottom), Math.max(left, right), Math.max(top, bottom)); }

    public boolean contains(int x, int y) { return !isEmpty() && x >= left && x < right && y >= top && y < bottom; }
    public boolean contains(int left, int top, int right, int bottom) {
        return !isEmpty() && this.left <= left && this.top <= top && this.right >= right && this.bottom >= bottom;
    }
    public boolean contains(Rect other) { return contains(other.left, other.top, other.right, other.bottom); }
    public static boolean intersects(Rect a, Rect b) { return a.intersects(b.left, b.top, b.right, b.bottom); }
    public boolean intersects(int left, int top, int right, int bottom) {
        return this.left < right && left < this.right && this.top < bottom && top < this.bottom;
    }
    /** Shrinks this rectangle to the intersection. Returns false and changes nothing if the two don't intersect. */
    public boolean intersect(int left, int top, int right, int bottom) {
        if (!intersects(left, top, right, bottom)) return false;
        set(Math.max(this.left, left), Math.max(this.top, top), Math.min(this.right, right), Math.min(this.bottom, bottom));
        return true;
    }
    public boolean intersect(Rect other) { return intersect(other.left, other.top, other.right, other.bottom); }
    public boolean setIntersect(Rect a, Rect b) {
        if (!intersects(a, b)) return false;
        set(Math.max(a.left, b.left), Math.max(a.top, b.top), Math.min(a.right, b.right), Math.min(a.bottom, b.bottom));
        return true;
    }
    public void union(int left, int top, int right, int bottom) {
        if (left >= right || top >= bottom) return;
        if (isEmpty()) set(left, top, right, bottom);
        else set(Math.min(this.left, left), Math.min(this.top, top), Math.max(this.right, right), Math.max(this.bottom, bottom));
    }
    public void union(Rect other) { union(other.left, other.top, other.right, other.bottom); }
    public void union(int x, int y) { set(Math.min(left, x), Math.min(top, y), Math.max(right, x), Math.max(bottom, y)); }

    @Override
    public boolean equals(Object other) {
        return other instanceof Rect rect && left == rect.left && top == rect.top && right == rect.right && bottom == rect.bottom;
    }
    @Override
    public int hashCode() { return 31 * (31 * (31 * left + top) + right) + bottom; }
    @Override
    public String toString() { return "Rect(" + left + ", " + top + " - " + right + ", " + bottom + ")"; }
    public String toShortString() { return "[" + left + "," + top + "][" + right + "," + bottom + "]"; }
    public String flattenToString() { return left + " " + top + " " + right + " " + bottom; }
    public static Rect unflattenFromString(String text) {
        var matcher = FLATTENED.matcher(text == null ? "" : text);
        if (!matcher.matches()) return null;
        return new Rect(Integer.parseInt(matcher.group(1)), Integer.parseInt(matcher.group(2)), Integer.parseInt(matcher.group(3)), Integer.parseInt(matcher.group(4)));
    }

    @Override
    public int describeContents() { return 0; }
    @Override
    public void writeToParcel(Parcel out, int flags) { for (int value : new int[] {left, top, right, bottom}) out.writeInt(value); }
    public void readFromParcel(Parcel in) { set(in.readInt(), in.readInt(), in.readInt(), in.readInt()); }
    public static final Parcelable.Creator<Rect> CREATOR = new Parcelable.Creator<>() {
        @Override
        public Rect createFromParcel(Parcel in) {
            Rect rect = new Rect();
            rect.readFromParcel(in);
            return rect;
        }
        @Override
        public Rect[] newArray(int size) { return new Rect[size]; }
    };
}
