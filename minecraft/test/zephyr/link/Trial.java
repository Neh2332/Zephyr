package zephyr.link;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.net.InetAddress;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import net.fabricmc.api.ClientModInitializer;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.core.registries.Registries;
import net.minecraft.world.Difficulty;
import net.minecraft.world.level.GameType;
import net.minecraft.world.level.LevelSettings;
import net.minecraft.world.level.WorldDataConfiguration;
import net.minecraft.world.level.levelgen.WorldOptions;
import net.minecraft.world.level.levelgen.presets.WorldPresets;

public final class Trial implements ClientModInitializer {
    private final List<String> lines = new ArrayList<>();
    private final Path report = Path.of("trial.txt").toAbsolutePath();

    @Override
    public void onInitializeClient() {
        Thread.ofPlatform().daemon().name("trial").start(this::go);
    }

    private void go() {
        try {
            Minecraft mc;
            while ((mc = Minecraft.getInstance()) == null) Thread.sleep(200);
            Minecraft game = mc;
            Thread.ofPlatform().daemon().name("trial-watch").start(() -> watch(game));
            while (!game.submit(() -> game.gui != null && game.gui.overlay() == null && game.gui.screen() instanceof TitleScreen).join()) Thread.sleep(250);
            game.submit(() -> org.lwjgl.sdl.SDLVideo.SDL_MinimizeWindow(game.getWindow().handle())).join();
            note("no world: " + send("mine wood", true));
            long seed = Long.parseLong(System.getenv().getOrDefault("TRIAL_SEED", "26"));
            game.execute(() -> game.createWorldOpenFlows().createFreshLevel("Trial", new LevelSettings("Trial", GameType.SURVIVAL, new LevelSettings.DifficultySettings(Difficulty.EASY, false, false), true, WorldDataConfiguration.DEFAULT), new WorldOptions(seed, true, false),
                lookup -> lookup.lookupOrThrow(Registries.WORLD_PRESET).getOrThrow(WorldPresets.NORMAL).value().createWorldDimensions(), new TitleScreen()));
            while (!game.submit(() -> game.player != null && game.level != null && game.gui.screen() == null).join()) Thread.sleep(250);
            Thread.sleep(3000);
            for (String given : System.getenv().getOrDefault("TRIAL_JOBS", "state;get an iron pickaxe;state").split(";")) {
                String job = given.split("!")[0];
                if (job.startsWith("wait ")) {
                    Thread.sleep(Long.parseLong(job.substring(5)) * 1000);
                    continue;
                }
                long from = System.currentTimeMillis(), halt = given.contains("!") ? Long.parseLong(given.split("!")[1]) * 1000 : 900_000;
                JsonObject got = send(job, true);
                String doing = "";
                while (!got.get("done").getAsBoolean()) {
                    Thread.sleep(200);
                    int id = got.has("job") ? got.get("job").getAsInt() : -1;
                    JsonObject next = ask("job", id);
                    next.addProperty("job", id);
                    if (!next.get("say").getAsString().equals(doing)) note("    " + (System.currentTimeMillis() - from) / 1000 + "s " + (doing = next.get("say").getAsString()));
                    got = next;
                    if (System.currentTimeMillis() - from > halt) {
                        send("stop", false);
                        halt += 900_000;
                    }
                }
                note((got.get("ok").getAsBoolean() ? "PASS " : "FAIL ") + job + " -> " + got.get("say").getAsString() + " (" + (System.currentTimeMillis() - from) / 1000 + "s)");
            }
        } catch (Throwable e) {
            note("CRASH " + e);
            Link.LOG.error("Trial failed", e);
        }
        Minecraft.getInstance().execute(Minecraft.getInstance()::stop);
    }

    private void watch(Minecraft game) {
        try {
            while (true) {
                game.submit(() -> {}).get(20, java.util.concurrent.TimeUnit.SECONDS);
                Thread.sleep(2000);
            }
        } catch (Exception e) {
            StringBuilder where = new StringBuilder("FROZE");
            Thread.getAllStackTraces().forEach((thread, trace) -> {
                if (thread.getName().equals("Render thread")) for (StackTraceElement one : trace) where.append("\n  ").append(one);
            });
            note(where.toString());
            Runtime.getRuntime().halt(3);
        }
    }

    private JsonObject send(String words, boolean fresh) throws Exception {
        return post(o -> {
            o.addProperty("say", words);
            o.addProperty("fresh", fresh);
        });
    }

    private JsonObject ask(String key, int value) throws Exception {
        return post(o -> o.addProperty(key, value));
    }

    private JsonObject post(java.util.function.Consumer<JsonObject> fill) throws Exception {
        JsonObject note = JsonParser.parseString(Files.readString(Link.home.resolve("minecraft.json"))).getAsJsonObject(), out = new JsonObject();
        out.addProperty("token", note.get("token").getAsString());
        fill.accept(out);
        try (Socket to = new Socket(InetAddress.getLoopbackAddress(), note.get("port").getAsInt())) {
            to.getOutputStream().write((out + "\n").getBytes(StandardCharsets.UTF_8));
            return JsonParser.parseString(new BufferedReader(new InputStreamReader(to.getInputStream(), StandardCharsets.UTF_8)).readLine()).getAsJsonObject();
        }
    }

    private void note(String line) {
        lines.add(line);
        Link.LOG.info("TRIAL {}", line);
        try {
            Files.write(report, lines);
        } catch (java.io.IOException e) {
            Link.LOG.error("No report", e);
        }
    }
}
