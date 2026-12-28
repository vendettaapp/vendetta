package android.graphics;

/** An affine transformation. Perspective isn't supported. */
public class Matrix {
    /** x' = a x + c y + e, y' = b x + d y + f */
    double a = 1, b, c, d = 1, e, f;

    public Matrix() {}
    public Matrix(Matrix other) { set(other); }

    public void set(Matrix other) {
        if (other == null) reset(); else set(other.a, other.b, other.c, other.d, other.e, other.f);
    }
    private void set(double a, double b, double c, double d, double e, double f) {
        this.a = a;
        this.b = b;
        this.c = c;
        this.d = d;
        this.e = e;
        this.f = f;
    }
    public void reset() { set(1, 0, 0, 1, 0, 0); }
    public boolean isIdentity() { return a == 1 && b == 0 && c == 0 && d == 1 && e == 0 && f == 0; }

    /** Returns the matrix that applies {@code first} and then {@code second}. */
    private static Matrix multiply(Matrix first, Matrix second) {
        Matrix m = new Matrix();
        m.set(second.a * first.a + second.c * first.b, second.b * first.a + second.d * first.b,
              second.a * first.c + second.c * first.d, second.b * first.c + second.d * first.d,
              second.a * first.e + second.c * first.f + second.e, second.b * first.e + second.d * first.f + second.f);
        return m;
    }
    private static Matrix translation(double x, double y) {
        Matrix m = new Matrix();
        m.set(1, 0, 0, 1, x, y);
        return m;
    }
    private static Matrix scaling(double x, double y, double px, double py) {
        Matrix m = new Matrix();
        m.set(x, 0, 0, y, px - x * px, py - y * py);
        return m;
    }
    private static Matrix rotation(double degrees, double px, double py) {
        // Exact for multiples of 90°, so that tiles are aligned with whole pixels.
        double quarter = degrees / 90;
        boolean isQuarter = quarter == Math.rint(quarter);
        double sin = isQuarter ? new double[] {0, 1, 0, -1}[Math.floorMod((long) quarter, 4)] : Math.sin(Math.toRadians(degrees));
        double cos = isQuarter ? new double[] {1, 0, -1, 0}[Math.floorMod((long) quarter, 4)] : Math.cos(Math.toRadians(degrees));
        Matrix m = new Matrix();
        m.set(cos, sin, -sin, cos, px - cos * px + sin * py, py - sin * px - cos * py);
        return m;
    }

    public boolean preConcat(Matrix other) { set(multiply(other, this)); return true; }
    public boolean postConcat(Matrix other) { set(multiply(this, other)); return true; }
    public boolean setConcat(Matrix a, Matrix b) { set(multiply(b, a)); return true; }
    public void setTranslate(float x, float y) { set(translation(x, y)); }
    public boolean preTranslate(float x, float y) { return preConcat(translation(x, y)); }
    public boolean postTranslate(float x, float y) { return postConcat(translation(x, y)); }
    public void setScale(float x, float y) { set(scaling(x, y, 0, 0)); }
    public void setScale(float x, float y, float px, float py) { set(scaling(x, y, px, py)); }
    public boolean preScale(float x, float y) { return preConcat(scaling(x, y, 0, 0)); }
    public boolean preScale(float x, float y, float px, float py) { return preConcat(scaling(x, y, px, py)); }
    public boolean postScale(float x, float y) { return postConcat(scaling(x, y, 0, 0)); }
    public boolean postScale(float x, float y, float px, float py) { return postConcat(scaling(x, y, px, py)); }
    public void setRotate(float degrees) { set(rotation(degrees, 0, 0)); }
    public void setRotate(float degrees, float px, float py) { set(rotation(degrees, px, py)); }
    public boolean preRotate(float degrees) { return preConcat(rotation(degrees, 0, 0)); }
    public boolean preRotate(float degrees, float px, float py) { return preConcat(rotation(degrees, px, py)); }
    public boolean postRotate(float degrees) { return postConcat(rotation(degrees, 0, 0)); }
    public boolean postRotate(float degrees, float px, float py) { return postConcat(rotation(degrees, px, py)); }

    public boolean invert(Matrix inverse) {
        double determinant = a * d - b * c;
        if (Math.abs(determinant) < 1e-12) return false;
        inverse.set(d / determinant, -b / determinant, -c / determinant, a / determinant, (c * f - d * e) / determinant, (b * e - a * f) / determinant);
        return true;
    }
    public void mapPoints(float[] points) {
        for (int i = 0; i + 1 < points.length; i += 2) {
            double x = points[i], y = points[i + 1];
            points[i] = (float) (a * x + c * y + e);
            points[i + 1] = (float) (b * x + d * y + f);
        }
    }
    public boolean mapRect(RectF rect) {
        float[] corners = {rect.left, rect.top, rect.right, rect.top, rect.right, rect.bottom, rect.left, rect.bottom};
        mapPoints(corners);
        rect.left = Math.min(Math.min(corners[0], corners[2]), Math.min(corners[4], corners[6]));
        rect.top = Math.min(Math.min(corners[1], corners[3]), Math.min(corners[5], corners[7]));
        rect.right = Math.max(Math.max(corners[0], corners[2]), Math.max(corners[4], corners[6]));
        rect.bottom = Math.max(Math.max(corners[1], corners[3]), Math.max(corners[5], corners[7]));
        return (b == 0 && c == 0) || (a == 0 && d == 0);
    }
}
