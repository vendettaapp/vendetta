package vendetta;

/**
 * Decodes and encodes images. The app implements the native methods with the system's image APIs, because the bundled Java has none,
 * and registers them by the names of this class and its methods. Pixels are ARGB, premultiplied by alpha.
 */
public final class Pictures {
    private Pictures() {}

    /** A separate class, so that this is checked on first use: the app can only register the native methods after this class was loaded. */
    private static final class Environment {
        static final boolean isInApp = isInApp();
    }

    /** The width in the upper 32 bits and the height in the lower ones, or 0 if the data isn't an image. */
    public static long size(byte[] data) { return Environment.isInApp ? nativeSize(data) : Desktop.size(data); }
    /** The results of {@link #decode}. */
    public static final int FAILED = 0, TRANSLUCENT = 1, OPAQUE = 2;

    /** Decodes an image into {@code pixels}, scaled to the given size. */
    public static int decode(byte[] data, int[] pixels, int width, int height) {
        return Environment.isInApp ? nativeDecode(data, pixels, width, height) : Desktop.decode(data, pixels, width, height);
    }
    public static byte[] encode(int[] pixels, int width, int height, boolean png, int quality) {
        return Environment.isInApp ? nativeEncode(pixels, width, height, png, quality) : Desktop.encode(pixels, width, height, png);
    }

    private static native long nativeSize(byte[] data);
    private static native int nativeDecode(byte[] data, int[] pixels, int width, int height);
    private static native byte[] nativeEncode(int[] pixels, int width, int height, boolean png, int quality);

    private static boolean isInApp() {
        try {
            nativeSize(new byte[0]);
            return true;
        } catch (UnsatisfiedLinkError e) {
            return false;
        }
    }

    /** Implementation with AWT for running the host on a computer. Never loaded in the app. */
    private static final class Desktop {
        private static java.awt.image.BufferedImage read(byte[] data) {
            try {
                return javax.imageio.ImageIO.read(new java.io.ByteArrayInputStream(data));
            } catch (java.io.IOException e) {
                return null;
            }
        }
        static long size(byte[] data) {
            var image = read(data);
            return image == null ? 0 : (long) image.getWidth() << 32 | image.getHeight();
        }
        static int decode(byte[] data, int[] pixels, int width, int height) {
            var image = read(data);
            if (image == null) return FAILED;
            var copy = new java.awt.image.BufferedImage(width, height, java.awt.image.BufferedImage.TYPE_INT_ARGB_PRE);
            var graphics = copy.createGraphics();
            graphics.setRenderingHint(java.awt.RenderingHints.KEY_INTERPOLATION, java.awt.RenderingHints.VALUE_INTERPOLATION_BILINEAR);
            graphics.drawImage(image, 0, 0, width, height, null);
            copy.getRaster().getDataElements(0, 0, width, height, pixels);
            return image.getColorModel().hasAlpha() ? TRANSLUCENT : OPAQUE;
        }
        static byte[] encode(int[] pixels, int width, int height, boolean png) {
            var type = png ? java.awt.image.BufferedImage.TYPE_INT_ARGB_PRE : java.awt.image.BufferedImage.TYPE_INT_RGB;
            var image = new java.awt.image.BufferedImage(width, height, type);
            image.getRaster().setDataElements(0, 0, width, height, pixels);
            var out = new java.io.ByteArrayOutputStream();
            try {
                javax.imageio.ImageIO.write(image, png ? "png" : "jpg", out);
            } catch (java.io.IOException e) {
                throw new java.io.UncheckedIOException(e);
            }
            return out.toByteArray();
        }
    }
}
