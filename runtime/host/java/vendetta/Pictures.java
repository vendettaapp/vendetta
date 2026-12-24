package vendetta;

/**
 * Turns pictures into pixels and back. The app does it with what the phone brings; this Java has nothing for it.
 * Pixels are ARGB with their colours already multiplied by alpha.
 */
public final class Pictures {
    private Pictures() {}

    /** In a class of its own, because the app adds its functions only once this one is there. */
    private static final class Place {
        static final boolean isInApp = isInApp();
    }

    /** Width in the upper half, height in the lower one, or 0 when this isn't a picture. */
    public static long size(byte[] data) { return Place.isInApp ? nativeSize(data) : Desktop.size(data); }
    /** What {@link #decode} answers. */
    public static final int FAILED = 0, SEE_THROUGH = 1, OPAQUE = 2;

    /** Scaled to the size asked for. {@code pixels} has room for all of it. */
    public static int decode(byte[] data, int[] pixels, int width, int height) {
        return Place.isInApp ? nativeDecode(data, pixels, width, height) : Desktop.decode(data, pixels, width, height);
    }
    public static byte[] encode(int[] pixels, int width, int height, boolean png, int quality) {
        return Place.isInApp ? nativeEncode(pixels, width, height, png, quality) : Desktop.encode(pixels, width, height, png);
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

    /** For trying it on a computer, whose Java can do it by itself. Never loaded in the app. */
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
            return image.getColorModel().hasAlpha() ? SEE_THROUGH : OPAQUE;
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
