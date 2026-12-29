package zephyr.link;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.HexFormat;
import java.util.Locale;
import net.fabricmc.api.ClientModInitializer;
import net.minecraft.client.Minecraft;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

public final class Link implements ClientModInitializer {
    static final Logger LOG = LoggerFactory.getLogger("Zephyr Link");
    private static final int LONGEST = 2000;
    static Path home;
    private static String token;

    @Override
    public void onInitializeClient() {
        byte[] secret = new byte[24];
        new SecureRandom().nextBytes(secret);
        token = HexFormat.of().formatHex(secret);
        try {
            home = folder();
            Files.createDirectories(home);
            ServerSocket door = new ServerSocket(0, 8, InetAddress.getLoopbackAddress());
            JsonObject note = new JsonObject();
            note.addProperty("port", door.getLocalPort());
            note.addProperty("token", token);
            note.addProperty("pid", ProcessHandle.current().pid());
            Path file = home.resolve("minecraft.json");
            Files.writeString(file, note.toString());
            file.toFile().deleteOnExit();
            Thread.ofPlatform().daemon().name("zephyr-link").start(() -> listen(door));
            Jobs.start();
        } catch (IOException e) {
            LOG.error("Zephyr can't connect to this game", e);
        }
    }

    static Path folder() {
        String set = System.getenv("ZEPHYR_DATA");
        if (set != null && !set.isBlank()) return Path.of(set);
        String os = System.getProperty("os.name").toLowerCase(Locale.ROOT), user = System.getProperty("user.home");
        if (os.contains("win")) return Path.of(System.getenv("LOCALAPPDATA"), "Zephyr");
        if (os.contains("mac")) return Path.of(user, "Library", "Application Support", "Zephyr");
        String data = System.getenv("XDG_DATA_HOME");
        return (data == null || data.isBlank() ? Path.of(user, ".local", "share") : Path.of(data)).resolve("Zephyr");
    }

    private static void listen(ServerSocket door) {
        while (true) {
            try {
                Socket guest = door.accept();
                Thread.ofVirtual().start(() -> serve(guest));
            } catch (IOException e) {
                LOG.warn("Zephyr's connection closed", e);
                return;
            }
        }
    }

    private static void serve(Socket guest) {
        try (guest) {
            guest.setSoTimeout(5000);
            BufferedReader in = new BufferedReader(new InputStreamReader(guest.getInputStream(), StandardCharsets.UTF_8));
            StringBuilder line = new StringBuilder();
            for (int c; (c = in.read()) != -1 && c != '\n'; ) {
                if (line.length() == LONGEST) return;
                line.append((char) c);
            }
            guest.getOutputStream().write((answer(line.toString()) + "\n").getBytes(StandardCharsets.UTF_8));
        } catch (IOException e) {
            LOG.debug("Zephyr hung up", e);
        }
    }

    private static JsonObject answer(String line) {
        JsonObject out = new JsonObject();
        try {
            JsonObject in = JsonParser.parseString(line).getAsJsonObject();
            if (!in.has("token") || !MessageDigest.isEqual(token.getBytes(StandardCharsets.UTF_8), in.get("token").getAsString().getBytes(StandardCharsets.UTF_8))) throw new Plan.Cannot("Wrong token");
            if (in.has("job")) return Jobs.report(in.get("job").getAsInt());
            return Jobs.order(in.get("say").getAsString(), in.has("fresh") && in.get("fresh").getAsBoolean());
        } catch (RuntimeException e) {
            Throwable why = e.getCause() instanceof Plan.Cannot cause ? cause : e;
            if (!(why instanceof Plan.Cannot)) LOG.warn("Zephyr sent something that didn't work", e);
            out.addProperty("done", true);
            out.addProperty("ok", false);
            out.addProperty("say", why instanceof Plan.Cannot ? why.getMessage() : "That didn't work in Minecraft");
            return out;
        }
    }

    public static void tick() {
        Minecraft mc = Minecraft.getInstance();
        try {
            Jobs.tick(mc);
        } catch (RuntimeException e) {
            LOG.error("Zephyr stopped playing", e);
            Jobs.stop("Something went wrong in the game");
        }
    }
}
