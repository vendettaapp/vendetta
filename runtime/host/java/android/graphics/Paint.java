package android.graphics;

/** Only the colour, alpha, style and colour filter affect drawing. The other properties can be set but do nothing. */
public class Paint {
    public enum Style { FILL, STROKE, FILL_AND_STROKE }
    public enum Cap { BUTT, ROUND, SQUARE }
    public enum Join { MITER, ROUND, BEVEL }
    public enum Align { LEFT, CENTER, RIGHT }

    public static final int ANTI_ALIAS_FLAG = 1;
    public static final int FILTER_BITMAP_FLAG = 2;
    public static final int DITHER_FLAG = 4;

    private int flags;
    private int color = 0xff000000;
    private Style style = Style.FILL;
    private Align align = Align.LEFT;
    private Cap cap = Cap.BUTT;
    private Join join = Join.MITER;
    private float strokeWidth;
    private float textSize = 12;
    private ColorFilter filter;
    private Typeface typeface;

    public Paint() {}
    public Paint(int flags) { this.flags = flags; }
    public Paint(Paint other) { set(other); }

    public void set(Paint other) {
        flags = other.flags;
        color = other.color;
        style = other.style;
        align = other.align;
        cap = other.cap;
        join = other.join;
        strokeWidth = other.strokeWidth;
        textSize = other.textSize;
        filter = other.filter;
        typeface = other.typeface;
    }
    public void reset() { set(new Paint()); }

    public int getFlags() { return flags; }
    public void setFlags(int flags) { this.flags = flags; }
    private void setFlag(int flag, boolean isEnabled) { flags = isEnabled ? flags | flag : flags & ~flag; }
    public final boolean isAntiAlias() { return (flags & ANTI_ALIAS_FLAG) != 0; }
    public void setAntiAlias(boolean isEnabled) { setFlag(ANTI_ALIAS_FLAG, isEnabled); }
    public final boolean isFilterBitmap() { return (flags & FILTER_BITMAP_FLAG) != 0; }
    public void setFilterBitmap(boolean isEnabled) { setFlag(FILTER_BITMAP_FLAG, isEnabled); }
    public final boolean isDither() { return (flags & DITHER_FLAG) != 0; }
    public void setDither(boolean isEnabled) { setFlag(DITHER_FLAG, isEnabled); }

    public int getColor() { return color; }
    public void setColor(int color) { this.color = color; }
    public int getAlpha() { return color >>> 24; }
    public void setAlpha(int alpha) { color = color & 0xffffff | alpha << 24; }
    public void setARGB(int a, int r, int g, int b) { color = a << 24 | r << 16 | g << 8 | b; }
    public ColorFilter getColorFilter() { return filter; }
    public ColorFilter setColorFilter(ColorFilter filter) { return this.filter = filter; }

    public Style getStyle() { return style; }
    public void setStyle(Style style) { this.style = style; }
    public float getStrokeWidth() { return strokeWidth; }
    public void setStrokeWidth(float width) { strokeWidth = width; }
    public Cap getStrokeCap() { return cap; }
    public void setStrokeCap(Cap cap) { this.cap = cap; }
    public Join getStrokeJoin() { return join; }
    public void setStrokeJoin(Join join) { this.join = join; }
    public float getTextSize() { return textSize; }
    public void setTextSize(float size) { textSize = size; }
    public Align getTextAlign() { return align; }
    public void setTextAlign(Align align) { this.align = align; }
    public Typeface getTypeface() { return typeface; }
    public Typeface setTypeface(Typeface typeface) { return this.typeface = typeface; }
}
