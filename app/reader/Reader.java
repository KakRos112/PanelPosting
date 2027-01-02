import android.accessibilityservice.AccessibilityServiceInfo;
import android.app.UiAutomation;
import android.graphics.Rect;
import android.os.HandlerThread;
import android.os.Looper;
import android.view.accessibility.AccessibilityNodeInfo;

/**
 * Membaca elemen layar tanpa menunggu layarnya diam. `uiautomator dump` selalu menunggu, sehingga gagal
 * di halaman yang terus berubah, misalnya profil TikTok dengan hitung mundur Flash Sale.
 * Hanya membaca; tidak pernah mengetuk. Hasilnya XML sederhana di keluaran standar.
 */
public class Reader {
    public static void main(String[] args) {
        int code = 1;
        try {
            HandlerThread thread = new HandlerThread("reader");
            thread.start();
            Class<?> face = Class.forName("android.app.IUiAutomationConnection");
            Object link = Class.forName("android.app.UiAutomationConnection").getConstructor().newInstance();
            java.lang.reflect.Constructor<UiAutomation> make = UiAutomation.class.getDeclaredConstructor(Looper.class, face);
            make.setAccessible(true);
            UiAutomation screen = make.newInstance(thread.getLooper(), link);
            UiAutomation.class.getMethod("connect", int.class).invoke(screen, UiAutomation.FLAG_DONT_SUPPRESS_ACCESSIBILITY_SERVICES);
            try {
                AccessibilityServiceInfo info = screen.getServiceInfo();
                info.flags |= AccessibilityServiceInfo.FLAG_REPORT_VIEW_IDS | AccessibilityServiceInfo.FLAG_INCLUDE_NOT_IMPORTANT_VIEWS;
                screen.setServiceInfo(info);
                AccessibilityNodeInfo root = null;
                for (int i = 0; i < 20 && root == null; i++) {
                    if (i > 0) Thread.sleep(100);
                    root = screen.getRootInActiveWindow();
                }
                if (root == null) throw new IllegalStateException("Tidak ada jendela aktif.");
                StringBuilder out = new StringBuilder("<?xml version='1.0' encoding='UTF-8'?><hierarchy>");
                write(root, out);
                System.out.write(out.append("</hierarchy>\n").toString().getBytes("UTF-8"));
                System.out.flush();
                code = 0;
            } finally {
                UiAutomation.class.getMethod("disconnect").invoke(screen);
            }
        } catch (Throwable error) {
            System.err.println(error + " / " + error.getCause());
        }
        System.exit(code);
    }

    private static void write(AccessibilityNodeInfo node, StringBuilder out) {
        if (!node.isVisibleToUser()) return;
        Rect at = new Rect();
        node.getBoundsInScreen(at);
        out.append("<node");
        put(out, "text", node.getText());
        put(out, "resource-id", node.getViewIdResourceName());
        put(out, "package", node.getPackageName());
        put(out, "content-desc", node.getContentDescription());
        put(out, "bounds", at.toShortString());
        out.append('>');
        for (int i = 0; i < node.getChildCount(); i++) {
            AccessibilityNodeInfo child = node.getChild(i);
            if (child != null) write(child, out);
        }
        out.append("</node>");
    }

    private static void put(StringBuilder out, String name, CharSequence value) {
        out.append(' ').append(name).append("=\"");
        String text = value == null ? "" : value.toString();
        for (int i = 0; i < text.length(); ) {
            int c = text.codePointAt(i);
            i += Character.charCount(c);
            boolean valid = c == 9 || c == 10 || c == 13 || (c >= 32 && c <= 0xD7FF) || (c >= 0xE000 && c <= 0xFFFD) || c >= 0x10000;
            if (!valid) continue;
            if (c < 32 || c == '&' || c == '<' || c == '>' || c == '"') out.append("&#").append(c).append(';');
            else out.appendCodePoint(c);
        }
        out.append('"');
    }
}
