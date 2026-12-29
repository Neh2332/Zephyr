package zephyr.link;

import net.minecraft.client.Minecraft;
import net.minecraft.util.Mth;

public final class View {
    private static final double SETTLE = 0.11;
    private static float yaw, pitch, share;
    private static long last;

    public static float yaw(float want) {
        long now = System.nanoTime();
        double passed = (now - last) / 1e9;
        last = now;
        boolean smooth = Jobs.busy() && passed < 0.5 && Minecraft.getInstance().options.getCameraType().isFirstPerson();
        share = smooth ? (float) (1 - Math.exp(-passed / SETTLE)) : 1;
        yaw += Mth.wrapDegrees(want - yaw) * share;
        return yaw;
    }

    public static float pitch(float want) {
        pitch += (want - pitch) * share;
        return pitch;
    }
}
