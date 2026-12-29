package zephyr.link;

import baritone.api.BaritoneAPI;
import baritone.api.IBaritone;
import baritone.api.pathing.goals.Goal;
import baritone.api.pathing.goals.GoalBlock;
import baritone.api.pathing.goals.GoalGetToBlock;
import baritone.api.pathing.goals.GoalNear;
import baritone.api.pathing.goals.GoalXZ;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.mojang.blaze3d.platform.InputConstants;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Collection;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.concurrent.CompletionException;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.function.BooleanSupplier;
import java.util.function.Consumer;
import java.util.function.Predicate;
import java.util.function.Supplier;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.stream.Stream;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.chat.Component;
import net.minecraft.util.Mth;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.AgeableMob;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.item.ItemEntity;
import net.minecraft.world.entity.monster.Enemy;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.inventory.AbstractContainerMenu;
import net.minecraft.world.inventory.AbstractFurnaceMenu;
import net.minecraft.world.inventory.ChestMenu;
import net.minecraft.world.inventory.ContainerInput;
import net.minecraft.world.inventory.CraftingMenu;
import net.minecraft.world.inventory.Slot;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.component.SwingAnimation;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.EntityHitResult;
import net.minecraft.world.phys.Vec3;

final class Jobs {
    private record Order(int id, String words) {}
    private record Ended(boolean ok, String say) {}
    private static final class Halt extends RuntimeException {
        Halt() { super(null, null, false, false); }
    }

    private static final Pattern PLACE = Pattern.compile("(-?\\d+)[,\\s]+(?:(-?\\d+)[,\\s]+)?(-?\\d+)");
    private static final Pattern WAY = Pattern.compile("(?:to the )?(forwards?|ahead|straight|backwards?|back|left|right|north|south|east|west)(?:\\s+(?:for\\s+)?(\\d+).*)?");
    private static final Set<String> MEAT = Set.of("beef", "porkchop", "mutton", "chicken");
    private static final List<String> SELF = List.of("jump", "sneak", "use", "hit");
    private static final Minecraft mc = Minecraft.getInstance();
    private static final LinkedBlockingQueue<Order> queue = new LinkedBlockingQueue<>();
    private static final Map<Integer, Ended> ended = new TreeMap<>();
    private static final Object beat = new Object();
    private static volatile Order now;
    private static volatile String doing = "", why = "Stopped", last = "";
    private static volatile int halts;
    private static int ids, worked;
    private static volatile long calm;
    private static boolean ready, paused;
    private static BlockPos death;
    private static Plan plan;
    private static Object planFor;

    static void start() {
        Thread.ofPlatform().daemon().name("zephyr-jobs").start(Jobs::work);
    }

    static boolean busy() {
        return now != null;
    }

    static JsonObject order(String words, boolean fresh) {
        Words.Ask ask = Words.ask(words);
        if (ask.verb().equals("state")) return told(true, true, on(Jobs::state));
        if (ask.verb().equals("stop")) {
            stop("Stopped");
            return told(true, true, "Stopped");
        }
        on(() -> {
            if (mc.player == null || mc.level == null) throw new Plan.Cannot("Minecraft is open but no world is loaded. Open one of your worlds first");
            if (!allowed()) throw new Plan.Cannot("I only play in worlds you host. Most servers ban automated play, so this one is off");
            return null;
        });
        if (fresh) stop("Switched to something else");
        synchronized (ended) {
            Order order = new Order(++ids, words);
            queue.add(order);
            JsonObject out = told(false, true, words);
            out.addProperty("job", order.id());
            return out;
        }
    }

    static JsonObject report(int id) {
        synchronized (ended) {
            Ended end = ended.get(id);
            if (end != null) return told(true, end.ok(), end.say());
        }
        Order current = now;
        return told(false, true, current != null && current.id() == id ? doing : "Waiting for the job before it");
    }

    private static JsonObject told(boolean done, boolean ok, String say) {
        JsonObject out = new JsonObject();
        out.addProperty("done", done);
        out.addProperty("ok", ok);
        out.addProperty("say", say);
        return out;
    }

    static void stop(String reason) {
        synchronized (ended) {
            why = reason;
            halts++;
            for (Order one; (one = queue.poll()) != null; ) ended.put(one.id(), new Ended(false, reason));
        }
        synchronized (beat) {
            beat.notifyAll();
        }
    }

    private static boolean allowed() {
        if (mc.hasSingleplayerServer()) return true;
        if (mc.getCurrentServer() == null) return false;
        try {
            Path file = Link.home.resolve("minecraft-servers.txt");
            String here = mc.getCurrentServer().ip.toLowerCase(Locale.ROOT).strip();
            return Files.exists(file) && Files.readAllLines(file).stream().anyMatch(l -> l.strip().toLowerCase(Locale.ROOT).equals(here));
        } catch (IOException e) {
            return false;
        }
    }

    private static void work() {
        while (true) {
            Order order;
            try {
                order = queue.take();
            } catch (InterruptedException e) {
                return;
            }
            worked = halts;
            doing = order.words();
            now = order;
            Ended end;
            try {
                on(() -> {
                    begin();
                    return null;
                });
                end = new Ended(true, run(Words.ask(order.words())));
            } catch (Halt e) {
                end = new Ended(false, why);
            } catch (Plan.Cannot e) {
                end = new Ended(false, e.getMessage());
            } catch (RuntimeException e) {
                Link.LOG.error("Zephyr couldn't finish: {}", order.words(), e);
                end = new Ended(false, "Something went wrong while " + doing);
            }
            synchronized (ended) {
                ended.put(order.id(), end);
                last = end.say();
            }
            mc.submit(Jobs::rest).join();
            Link.LOG.info("{} -> {}", order.words(), end.say());
        }
    }

    private static void begin() {
        if (!ready) {
            var set = BaritoneAPI.getSettings();
            set.freeLook.value = false;
            set.randomLooking.value = 0.0;
            set.randomLooking113.value = 0.0;
            set.chatControl.value = false;
            set.prefixControl.value = false;
            set.allowInventory.value = true;
            set.avoidance.value = true;
            set.logger.value = line -> Link.LOG.info("Path: {}", line.getString());
            baritone().getPathingControlManager().registerProcess(new Reflex());
            ready = true;
        }
        BaritoneAPI.getSettings().legitMine.value = !mc.hasSingleplayerServer();
        if (!paused) {
            paused = true;
            wasPausing = mc.options.pauseOnLostFocus;
        }
        mc.options.pauseOnLostFocus = false;
        if (mc.gui.screen() != null) {
            if (mc.player.containerMenu != mc.player.inventoryMenu) mc.player.closeContainer();
            mc.gui.setScreen(null);
        }
    }

    private static boolean wasPausing;

    private static void rest() {
        now = null;
        halt();
        if (mc.player != null && mc.player.containerMenu != mc.player.inventoryMenu) mc.player.closeContainer();
        if (paused && queue.isEmpty()) {
            mc.options.pauseOnLostFocus = wasPausing;
            paused = false;
        }
        if (mc.player != null) mc.player.sendOverlayMessage(Component.literal("Zephyr: " + last));
    }

    private static void halt() {
        Reflex.clear();
        if (ready) baritone().getPathingBehavior().cancelEverything();
    }

    static void tick(Minecraft game) {
        LocalPlayer me = game.player;
        if (busy()) {
            if (me == null || game.level == null) stop("The world closed");
            else if (me.isDeadOrDying()) {
                if (halts == worked) {
                    death = me.blockPosition();
                    stop("I died at " + spot(death) + ". Say go to death to fetch your things");
                    me.respawn();
                    game.gui.setScreen(null);
                }
            } else if (halts == worked) {
                if (game.gui.screen() == null && game.isWindowActive() && taken()) stop("You took over");
                Reflex.tick(game, me);
                if (me.tickCount % 20 == 0) me.sendOverlayMessage(Component.literal("Zephyr: " + doing));
            }
        }
        if (!Reflex.interrupting()) calm++;
        synchronized (beat) {
            beat.notifyAll();
        }
    }

    private static boolean taken() {
        for (int key : new int[] {InputConstants.KEY_W, InputConstants.KEY_A, InputConstants.KEY_S, InputConstants.KEY_D}) if (InputConstants.isKeyDown(key)) return true;
        return false;
    }

    private static IBaritone baritone() {
        return BaritoneAPI.getProvider().getPrimaryBaritone();
    }

    private static <T> T on(Supplier<T> task) {
        if (mc.isSameThread()) return task.get();
        if (Thread.currentThread().getName().equals("zephyr-jobs") && halts != worked) throw new Halt();
        try {
            return mc.submit(task).join();
        } catch (CompletionException e) {
            if (e.getCause() instanceof RuntimeException cause) throw cause;
            throw e;
        }
    }

    private static void act(Consumer<LocalPlayer> task) {
        on(() -> {
            if (mc.player == null) throw new Halt();
            task.accept(mc.player);
            return null;
        });
    }

    private static <T> T see(java.util.function.Function<LocalPlayer, T> look) {
        return on(() -> {
            if (mc.player == null) throw new Halt();
            return look.apply(mc.player);
        });
    }

    private static void ticks(int count) {
        long end = calm + count;
        while (calm < end) next();
    }

    private static void next() {
        synchronized (beat) {
            try {
                beat.wait(1000);
            } catch (InterruptedException e) {
                throw new Halt();
            }
        }
        if (halts != worked) throw new Halt();
    }

    private static boolean until(double seconds, BooleanSupplier met) {
        long end = calm + (long) (seconds * 20);
        while (true) {
            if (on(met::getAsBoolean)) return true;
            if (calm >= end) return false;
            next();
        }
    }

    private static String run(Words.Ask ask) {
        String rest = ask.rest();
        return switch (ask.verb()) {
            case "get" -> get(ask.count(), rest);
            case "mine" -> mine(ask.count(), rest);
            case "go" -> go(rest);
            case "follow" -> follow(rest);
            case "explore" -> explore(rest);
            case "farm" -> farm();
            case "kill" -> kill(ask.count(), rest);
            case "eat" -> eat();
            case "equip" -> equip(rest);
            case "place" -> place(rest);
            case "sleep" -> sleep();
            case "store" -> store(rest);
            case "take" -> take(ask.count(), rest);
            case "drop" -> drop(ask.count(), rest);
            case "save" -> save(rest);
            case "look" -> look(rest);
            case "say" -> say(rest);
            case "jump", "sneak", "use", "hit" -> self(ask.verb());
            default -> throw new Plan.Cannot("I can get, mine, go, follow, explore, farm, kill, eat, equip, place, sleep, store, take, drop, save, look, say, jump, sneak, use, hit or stop. I don't know " + ask.verb());
        };
    }

    private static String get(int count, String what) {
        if (what.matches("(?:some )?(?:food|meat|something to eat)")) return feed(count == 0 ? 8 : count);
        List<List<String>> all = Words.items(what, false, Hands::real);
        for (List<String> one : all) fetch(one, count == 0 ? 1 : count, false);
        if (all.size() > 1 && what.contains("armo")) wear();
        return "Got " + (count > 1 ? count + " " : "") + what;
    }

    private static String mine(int count, String what) {
        if (what.isEmpty()) throw new Plan.Cannot("Tell me what to mine");
        String single = Words.one(what.replace(' ', '_'));
        int many = count == 0 ? 8 : count;
        List<String> wanted;
        try {
            wanted = Words.items(what, true, Hands::real).getFirst();
        } catch (Plan.Cannot e) {
            if (!BuiltInRegistries.BLOCK.containsKey(net.minecraft.resources.Identifier.withDefaultNamespace(single))) throw e;
            wanted = List.of(single);
        }
        List<String> yields = wanted;
        Plan.Dig dig = wanted == Plan.LOGS ? Plan.ANY_LOG : Plan.DIGS.get(wanted.getFirst());
        if (dig == null) dig = new Plan.Dig(wanted.getFirst(), wanted, List.of(), wanted, 1, 1);
        int had = see(me -> Hands.count(me, yields));
        prepare(dig.tier());
        gather(dig, many);
        return "Collected " + (see(me -> Hands.count(me, yields)) - had) + " " + yields.getFirst().replace('_', ' ').replaceFirst("^oak log", "logs");
    }

    private static Plan plan() {
        return on(() -> {
            Object world = mc.level.registryAccess();
            if (plan == null || planFor != world) {
                plan = new Plan(Hands.recipes(mc));
                planFor = world;
            }
            return plan;
        });
    }

    private static void prepare(int tier) {
        achieve(() -> see(me -> plan().tool(tier, Hands.counts(me), Hands.stations(mc, me))));
    }

    private static void fetch(List<String> options, int count, boolean more) {
        int goal = more ? count + see(me -> Hands.count(me, options)) : count;
        achieve(() -> see(me -> Hands.count(me, options) >= goal ? List.<Plan.Step>of() : plan().steps(options, goal, Hands.counts(me), Hands.stations(mc, me))));
    }

    private static void achieve(Supplier<List<Plan.Step>> next) {
        int failed = 0;
        for (int turn = 0; turn < 200; turn++) {
            List<Plan.Step> steps = next.get();
            if (steps.isEmpty()) return;
            Plan.Step step = steps.getFirst();
            doing = step.words();
            try {
                if (step.make() == null) gather(step.dig(), step.count());
                else if (step.make().smelt()) smelt(step.make(), step.count());
                else craft(step.make(), step.count());
                failed = 0;
            } catch (Plan.Cannot e) {
                Link.LOG.info("Trying again: {}", e.getMessage());
                act(me -> halt());
                if (++failed == 4) throw e;
                ticks(20);
            }
        }
        throw new Plan.Cannot("That is taking too many steps");
    }

    private static void gather(Plan.Dig dig, int count) {
        int goal = count + see(me -> Hands.count(me, dig.yields()));
        BooleanSupplier met = () -> Hands.count(mc.player, dig.yields()) >= goal;
        if (!dig.mobs().isEmpty()) {
            hunt(dig.mobs()::contains, met);
            return;
        }
        doing = "collecting " + count + " " + dig.name().replace('_', ' ');
        for (int tries = 0; tries < 6; tries++) {
            tidy(dig.yields());
            act(me -> baritone().getMineProcess().mine(dig.blocks().stream().map(Hands::block).toArray(net.minecraft.world.level.block.Block[]::new)));
            boolean moving = true;
            while (moving) {
                Vec3 from = see(LocalPlayer::position);
                int had = see(me -> Hands.count(me, dig.yields()));
                if (until(45, () -> met.getAsBoolean() || !baritone().getMineProcess().isActive())) break;
                moving = see(me -> me.position().distanceTo(from) > 1.5 || Hands.count(me, dig.yields()) > had);
                if (see(me -> me.getInventory().getFreeSlot() < 0)) moving = false;
            }
            act(me -> baritone().getPathingBehavior().cancelEverything());
            if (on(met::getAsBoolean)) return;
            wander(30, met);
        }
        throw new Plan.Cannot("I couldn't find enough " + dig.name().replace('_', ' ') + " around here");
    }

    private static void wander(int seconds, BooleanSupplier met) {
        act(me -> baritone().getExploreProcess().explore(me.getBlockX(), me.getBlockZ()));
        until(seconds, met);
        act(me -> baritone().getPathingBehavior().cancelEverything());
    }

    private static LivingEntity nearest(LocalPlayer me, Predicate<LivingEntity> fit, double reach) {
        LivingEntity best = null;
        for (Entity one : mc.level.entitiesForRendering())
            if (one instanceof LivingEntity mob && one != me && mob.isAlive() && me.distanceTo(mob) < reach && fit.test(mob) && (best == null || me.distanceTo(mob) < me.distanceTo(best))) best = mob;
        return best;
    }

    private static boolean game(LivingEntity mob) {
        return !(mob instanceof Player) && !mob.hasCustomName() && !(mob instanceof AgeableMob young && young.isBaby());
    }

    private static void hunt(Predicate<String> kinds, BooleanSupplier met) {
        for (int tries = 0; tries < 400; tries++) {
            if (on(met::getAsBoolean)) return;
            LivingEntity mob = see(me -> nearest(me, m -> game(m) && kinds.test(Hands.id(m)), 80));
            if (mob == null) {
                wander(300, () -> nearest(mc.player, m -> game(m) && kinds.test(Hands.id(m)), 60) != null);
                if (see(me -> nearest(me, m -> game(m) && kinds.test(Hands.id(m)), 80)) == null) throw new Plan.Cannot("I couldn't find any around here");
                continue;
            }
            Reflex.prey = mob;
            until(60, () -> !mob.isAlive());
            Reflex.prey = null;
            ticks(12);
            collect();
        }
    }

    private static void collect() {
        if (see(me -> loot(me) == null)) return;
        act(me -> baritone().getFollowProcess().pickup(stack -> true));
        until(8, () -> loot(mc.player) == null);
        act(me -> baritone().getFollowProcess().cancel());
    }

    private static ItemEntity loot(LocalPlayer me) {
        for (Entity one : mc.level.entitiesForRendering()) if (one instanceof ItemEntity item && item.isAlive() && me.distanceTo(item) < 10) return item;
        return null;
    }

    private static String kill(int count, String what) {
        boolean any = what.isEmpty() || what.matches(".*\\b(?:monsters?|mobs?|hostiles?|enem(?:y|ies)|nearby|everything|them|that|it)\\b.*");
        String kind = any ? "" : Words.known(what, id -> BuiltInRegistries.ENTITY_TYPE.containsKey(net.minecraft.resources.Identifier.withDefaultNamespace(id)));
        if (kind == null) throw new Plan.Cannot("Minecraft has no mob called " + what);
        int many = count == 0 ? 1 : count, done = 0, lost = 0;
        if (any || !Set.of("cow", "pig", "sheep", "chicken", "rabbit", "cod", "salmon", "squid").contains(kind)) {
            doing = "getting ready to fight";
            wear();
            if (see(me -> Hands.find(me, s -> Hands.id(s).matches(".*_(sword|axe)"))) < 0) fetch(List.of("stone_sword"), 1, false);
        }
        for (; done < many; done++) {
            doing = "fighting " + (any ? "monsters" : what);
            LivingEntity[] mob = {null};
            Predicate<LivingEntity> fit = m -> (any ? m instanceof Enemy && !Reflex.foolish(m) : Hands.id(m).equals(kind) && game(m)) && (!(m instanceof Enemy) || Math.abs(m.getY() - mc.player.getY()) < 7 || mc.level.canSeeSky(m.blockPosition()));
            if (on(() -> !Reflex.fit(mc.player))) {
                doing = "getting my health back";
                until(60, () -> Reflex.fit(mc.player));
                doing = "fighting " + (any ? "monsters" : what);
            }
            if (see(me -> nearest(me, fit, 80)) == null) {
                if (any) break;
                wander(300, () -> nearest(mc.player, fit, 60) != null);
            }
            mob[0] = see(me -> nearest(me, fit, 80));
            if (mob[0] == null) break;
            Reflex.prey = mob[0];
            until(60, () -> !mob[0].isAlive());
            Reflex.prey = null;
            if (mob[0].isAlive() || !mob[0].isDeadOrDying()) {
                if (++lost > 3) throw new Plan.Cannot("I killed " + done + " but couldn't reach the rest");
                done--;
                continue;
            }
            if (any) many = Math.max(many, done + 2);
        }
        ticks(12);
        collect();
        if (done == 0) throw new Plan.Cannot("I don't see any " + (any ? "monsters" : what) + " I can get to around here");
        return "Killed " + done;
    }

    private static String feed(int count) {
        List<String> cooked = MEAT.stream().map(m -> "cooked_" + m).toList();
        List<String> both = Stream.concat(MEAT.stream(), cooked.stream()).toList();
        int goal = count + see(me -> Hands.count(me, cooked));
        doing = "hunting for food";
        hunt(Set.of("cow", "pig", "sheep", "chicken")::contains, () -> Hands.count(mc.player, both) >= goal);
        for (String raw : MEAT) {
            int have = see(me -> Hands.count(me, List.of(raw)));
            if (have > 0) fetch(List.of("cooked_" + raw), have, true);
        }
        return "Got " + see(me -> Hands.count(me, cooked)) + " cooked food";
    }

    private static boolean head(Goal goal, double seconds) {
        act(me -> baritone().getCustomGoalProcess().setGoalAndPath(goal));
        ticks(3);
        until(seconds, () -> !baritone().getCustomGoalProcess().isActive());
        return see(me -> goal.isInGoal(me.getBlockX(), Mth.floor(me.getY() + 0.1251), me.getBlockZ()));
    }

    private static boolean aim(Vec3 at) {
        act(me -> Reflex.look(at));
        boolean there = until(3, () -> {
            Vec3 way = at.subtract(mc.player.getEyePosition()).normalize();
            return way.dot(mc.player.getLookAngle()) > 0.999;
        });
        act(me -> Reflex.look(null));
        return there;
    }

    private static void press(BlockHitResult hit) {
        aim(hit.getLocation());
        act(me -> {
            mc.gameMode.useItemOn(me, InteractionHand.MAIN_HAND, hit);
            me.swing(InteractionHand.MAIN_HAND, SwingAnimation.DEFAULT, true);
        });
    }

    private static BlockPos put(String item) {
        String words = item.replace('_', ' ');
        BlockHitResult spot = see(me -> Hands.spot(mc, me, item.endsWith("_bed")));
        if (spot == null) {
            BlockPos dig = see(me -> me.blockPosition().relative(me.getDirection()));
            clear(dig.above());
            clear(dig);
            spot = see(me -> Hands.spot(mc, me, false));
        }
        if (spot == null) throw new Plan.Cannot("There is no room to place the " + words);
        Reflex.hold = true;
        try {
            if (!see(me -> Hands.select(mc, me, Hands.find(me, s -> Hands.id(s).equals(item))))) throw new Plan.Cannot("I have no " + words);
            ticks(2);
            press(spot);
            BlockPos at = spot.getBlockPos().above();
            if (!until(2, () -> Hands.id(mc.level.getBlockState(at)).equals(item))) throw new Plan.Cannot("The " + words + " wouldn't go there");
            return at;
        } finally {
            Reflex.hold = false;
        }
    }

    private static void clear(BlockPos at) {
        if (see(me -> mc.level.getBlockState(at).isAir())) return;
        Reflex.hold = true;
        try {
            aim(Vec3.atCenterOf(at));
            boolean gone = until(12, () -> {
                if (mc.level.getBlockState(at).isAir()) return true;
                mc.gameMode.continueDestroyBlock(at, Direction.UP);
                mc.player.swing(InteractionHand.MAIN_HAND, SwingAnimation.DEFAULT, true);
                return false;
            });
            act(me -> mc.gameMode.stopDestroyBlock());
            if (!gone) throw new Plan.Cannot("I couldn't break that block");
        } finally {
            Reflex.hold = false;
        }
    }

    private static void open(Predicate<String> blocks, String name, Class<? extends AbstractContainerMenu> kind) {
        if (see(me -> kind.isInstance(me.containerMenu))) return;
        BlockPos at = see(me -> Hands.near(mc, me, blocks, 20));
        if (at == null) at = put(name);
        BlockPos block = at;
        if (see(me -> !me.isWithinBlockInteractionRange(block, -1)) && !head(new GoalGetToBlock(block), 60)) throw new Plan.Cannot("I couldn't reach the " + name.replace('_', ' '));
        Reflex.hold = true;
        try {
            for (int tries = 0; tries < 3; tries++) {
                press(new BlockHitResult(Vec3.atCenterOf(block).add(0, 0.45, 0), Direction.UP, block, false));
                if (until(1.5, () -> kind.isInstance(mc.player.containerMenu))) return;
            }
        } finally {
            Reflex.hold = false;
        }
        throw new Plan.Cannot("The " + name.replace('_', ' ') + " wouldn't open");
    }

    private static void close() {
        act(me -> {
            if (me.containerMenu != me.inventoryMenu) me.closeContainer();
        });
    }

    private static void craft(Plan.Make make, int times) {
        tidy(List.of());
        if (make.table()) open("crafting_table"::equals, "crafting_table", CraftingMenu.class);
        else close();
        Reflex.hold = true;
        try {
            int wide = make.table() ? 3 : 2;
            List<List<String>> cells = on(() -> Hands.cells(make, wide));
            for (int left = times; left > 0; ) {
                int batch = Math.min(left, 16);
                for (int i = 0; i < cells.size(); i++) {
                    if (cells.get(i).isEmpty()) continue;
                    int cell = i;
                    AbstractContainerMenu menu = see(me -> me.containerMenu);
                    if (make.table() != menu instanceof CraftingMenu) throw new Plan.Cannot("The crafting table closed");
                    if (see(me -> Hands.put(mc, me, cells.get(cell), cell + 1, batch)) < batch) {
                        clean(wide);
                        throw new Plan.Cannot("I ran out of parts for " + make.result().replace('_', ' '));
                    }
                    ticks(1);
                }
                if (!until(2, () -> mc.player.containerMenu.getSlot(0).hasItem())) {
                    clean(wide);
                    throw new Plan.Cannot("The " + make.result().replace('_', ' ') + " recipe didn't fit");
                }
                act(me -> Hands.click(mc, me, 0, 0, ContainerInput.QUICK_MOVE));
                ticks(2);
                clean(wide);
                left -= batch;
            }
        } finally {
            Reflex.hold = false;
        }
        close();
    }

    private static void clean(int wide) {
        act(me -> {
            for (int i = 1; i <= wide * wide; i++) if (me.containerMenu.getSlot(i).hasItem()) Hands.click(mc, me, i, 0, ContainerInput.QUICK_MOVE);
        });
    }

    private static void smelt(Plan.Make make, int times) {
        List<String> result = List.of(make.result());
        int goal = see(me -> Hands.count(me, result)) + times;
        boolean loaded = false;
        for (int tries = 0; tries < 6 && see(me -> Hands.count(me, result)) < goal; tries++) {
            open("furnace"::equals, "furnace", AbstractFurnaceMenu.class);
            Reflex.hold = true;
            try {
                if (!loaded) {
                    act(me -> {
                        for (int i = 0; i < 3; i++) if (me.containerMenu.getSlot(i).hasItem()) Hands.click(mc, me, i, 0, ContainerInput.QUICK_MOVE);
                    });
                    ticks(2);
                    act(me -> {
                        Hands.put(mc, me, make.parts().getFirst(), 0, times);
                        Hands.put(mc, me, Plan.COAL, 1, (times + 7) / 8);
                    });
                    loaded = true;
                }
                int left = goal - see(me -> Hands.count(me, result));
                until(left * 10.5 + 5, () -> !(mc.player.containerMenu instanceof AbstractFurnaceMenu) || mc.player.containerMenu.getSlot(2).getItem().getCount() >= Math.min(left, 64));
                if (see(me -> me.containerMenu instanceof AbstractFurnaceMenu)) act(me -> Hands.click(mc, me, 2, 0, ContainerInput.QUICK_MOVE));
                ticks(3);
            } finally {
                Reflex.hold = false;
            }
        }
        close();
        if (see(me -> Hands.count(me, result)) < goal) throw new Plan.Cannot("The furnace didn't finish");
    }

    private static void tidy(Collection<String> keep) {
        if (see(me -> free(me) > 3)) return;
        close();
        for (String junk : Hands.JUNK) {
            if (keep.contains(junk)) continue;
            while (see(me -> Hands.count(me, List.of(junk)) > (junk.startsWith("cobble") ? 128 : 0))) {
                act(me -> Hands.click(mc, me, Hands.slot(me.inventoryMenu, true, s -> Hands.id(s).equals(junk)), 1, ContainerInput.THROW));
                ticks(2);
            }
        }
    }

    private static int free(LocalPlayer me) {
        return (int) me.getInventory().getNonEquipmentItems().stream().filter(ItemStack::isEmpty).count();
    }

    private static String go(String rest) {
        String to = rest.replaceFirst("^(?:over |back )?(?:to )?(?:the )?(?:nearest |closest )?", "");
        Matcher at = PLACE.matcher(to);
        if (at.find()) {
            int x = Integer.parseInt(at.group(1)), z = Integer.parseInt(at.group(3));
            Goal goal = at.group(2) == null ? new GoalXZ(x, z) : new GoalNear(new BlockPos(x, Integer.parseInt(at.group(2)), z), 1);
            return arrive(goal, x + " " + z);
        }
        Matcher way = WAY.matcher(rest);
        if (way.matches()) {
            int far = way.group(2) == null ? 10 : Integer.parseInt(way.group(2));
            return arrive(see(me -> GoalXZ.fromDirection(me.position(), bearing(me, way.group(1)), far)), "there");
        }
        if (to.matches("up|surface|outside")) return arrive(see(me -> new GoalBlock(me.getBlockX(), mc.level.getHeight(Heightmap.Types.MOTION_BLOCKING_NO_LEAVES, me.getBlockX(), me.getBlockZ()), me.getBlockZ())), "the surface");
        if (to.matches("(?:where i died|death|my (?:stuff|things|grave))")) {
            if (death == null) throw new Plan.Cannot("I haven't died since the game opened");
            String done = arrive(new GoalNear(death, 1), "where I died");
            collect();
            return done;
        }
        BlockPos kept = places().get(to.replaceFirst("^my ", ""));
        if (kept != null) return arrive(new GoalNear(kept, 1), to);
        LivingEntity who = who(to);
        if (who != null) return arrive(see(me -> new GoalNear(who.blockPosition(), 2)), to);
        String id = to.equals("water") || to.equals("lava") ? to : Words.name(to, one -> Hands.real(one) && BuiltInRegistries.BLOCK.containsKey(net.minecraft.resources.Identifier.withDefaultNamespace(one)));
        doing = "going to " + to;
        BlockPos close = see(me -> Hands.near(mc, me, id::equals, 48));
        if (close != null) return arrive(new GoalGetToBlock(close), to);
        act(me -> baritone().getGetToBlockProcess().getToBlock(Hands.block(id)));
        ticks(20);
        until(600, () -> !baritone().getGetToBlockProcess().isActive());
        if (see(me -> Hands.near(mc, me, id::equals, 5)) == null) throw new Plan.Cannot("I couldn't find " + to + " around here");
        return "I'm at the " + to;
    }

    private static float bearing(LocalPlayer me, String way) {
        return switch (way.charAt(0)) {
            case 'n' -> 180;
            case 'e' -> -90;
            case 'w' -> 90;
            case 'l' -> me.getYRot() - 90;
            case 'r' -> me.getYRot() + 90;
            case 'b' -> me.getYRot() + 180;
            default -> way.equals("south") ? 0 : me.getYRot();
        };
    }

    private static String arrive(Goal goal, String name) {
        doing = "going to " + name;
        for (int tries = 0; tries < 3; tries++) if (head(goal, 1800)) return "I'm at " + name;
        throw new Plan.Cannot("I couldn't find a way to " + name);
    }

    private static LivingEntity who(String name) {
        String kind = Words.one(name.replace(' ', '_'));
        return see(me -> nearest(me, m -> m.getName().getString().equalsIgnoreCase(name) || Hands.id(m).equals(kind), 128));
    }

    private static String follow(String name) {
        LivingEntity who = see(me -> name.isEmpty() || name.equals("me") ? nearest(me, m -> m instanceof Player, 128) : null);
        LivingEntity target = who != null ? who : who(name);
        if (target == null) throw new Plan.Cannot("I don't see " + (name.isEmpty() ? "anyone to follow" : name));
        doing = "following " + target.getName().getString();
        act(me -> baritone().getFollowProcess().follow(one -> one.getUUID().equals(target.getUUID())));
        until(3600, () -> !baritone().getFollowProcess().isActive() || !target.isAlive());
        return "I lost " + target.getName().getString();
    }

    private static String explore(String rest) {
        Matcher time = Pattern.compile("(\\d+)").matcher(rest);
        int minutes = time.find() ? Math.clamp(Integer.parseInt(time.group(1)), 1, 60) : 5;
        doing = "exploring";
        Vec3 from = see(LocalPlayer::position);
        wander(minutes * 60, () -> false);
        return "Explored for " + minutes + " minutes and went " + Math.round((double) see(me -> me.position().distanceTo(from))) + " blocks";
    }

    private static String farm() {
        doing = "farming";
        act(me -> baritone().getFarmProcess().farm(48));
        ticks(40);
        until(3600, () -> !baritone().getFarmProcess().isActive());
        return "Finished farming";
    }

    private static String eat() {
        if (see(me -> Hands.food(me)) < 0) throw new Plan.Cannot("I have nothing to eat");
        int had = see(me -> me.getFoodData().getFoodLevel());
        if (had >= 20) return "I'm not hungry";
        Reflex.hold = true;
        act(me -> Hands.select(mc, me, Hands.food(me)));
        act(me -> mc.options.keyUse.setDown(true));
        try {
            if (!until(5, () -> mc.player.getFoodData().getFoodLevel() > had)) throw new Plan.Cannot("I couldn't eat that");
        } finally {
            mc.submit(() -> mc.options.keyUse.setDown(false));
            Reflex.hold = false;
        }
        return "Ate something";
    }

    private static void wear() {
        for (EquipmentSlot slot : List.of(EquipmentSlot.HEAD, EquipmentSlot.CHEST, EquipmentSlot.LEGS, EquipmentSlot.FEET)) {
            if (see(me -> Hands.better(me, slot)) < 0) continue;
            Reflex.hold = true;
            act(me -> Hands.select(mc, me, Hands.better(me, slot)));
            ticks(2);
            act(me -> mc.gameMode.useItem(me, InteractionHand.MAIN_HAND));
            ticks(4);
            Reflex.hold = false;
        }
    }

    private static String equip(String what) {
        if (what.matches(".*\\barmou?r\\b.*")) {
            wear();
            return "Wearing the best armor I have";
        }
        if (what.matches(".*\\bweapon\\b.*")) {
            act(me -> Hands.weapon(mc, me));
            return "Holding my best weapon";
        }
        String item = Words.items(what, false, Hands::real).getFirst().getFirst();
        int slot = see(me -> Hands.find(me, s -> Hands.id(s).equals(item)));
        if (slot < 0) slot = see(me -> Hands.find(me, s -> Hands.id(s).endsWith("_" + item)));
        int found = slot;
        if (found < 0) throw new Plan.Cannot("I don't have " + what);
        boolean worn = see(me -> {
            var part = me.getInventory().getItem(found).get(DataComponents.EQUIPPABLE);
            Hands.select(mc, me, found);
            return part != null && part.swappable() && part.slot().isArmor();
        });
        if (worn) {
            ticks(2);
            act(me -> mc.gameMode.useItem(me, InteractionHand.MAIN_HAND));
        }
        return (worn ? "Wearing " : "Holding ") + what;
    }

    private static String place(String what) {
        String item = Words.items(what, false, Hands::real).getFirst().getFirst();
        put(item);
        return "Placed " + what;
    }

    private static String sleep() {
        if (!see(me -> mc.level.isDarkOutside())) throw new Plan.Cannot("It isn't night yet");
        Predicate<String> bed = id -> id.endsWith("_bed");
        BlockPos at = see(me -> Hands.near(mc, me, bed, 32));
        boolean mine = at == null;
        if (mine) {
            String own = see(me -> {
                int slot = Hands.find(me, s -> bed.test(Hands.id(s)));
                return slot < 0 ? null : Hands.id(me.getInventory().getItem(slot));
            });
            if (own == null) fetch(List.of(own = "white_bed"), 1, false);
            at = put(own);
        } else if (!head(new GoalGetToBlock(at), 120)) throw new Plan.Cannot("I couldn't reach the bed");
        BlockPos block = at;
        doing = "sleeping";
        Reflex.hold = true;
        try {
            press(new BlockHitResult(Vec3.atCenterOf(block), Direction.UP, block, false));
            if (!until(3, () -> mc.player.isSleeping())) throw new Plan.Cannot("I can't sleep right now. Monsters may be near");
            until(30, () -> !mc.player.isSleeping());
        } finally {
            Reflex.hold = false;
        }
        if (mine) {
            clear(block);
            ticks(10);
            collect();
        }
        return "Slept until morning";
    }

    private static void chest() {
        if (see(me -> Hands.near(mc, me, id -> id.equals("chest") || id.equals("barrel"), 20)) == null) throw new Plan.Cannot("I don't see a chest near here");
        open(id -> id.equals("chest") || id.equals("barrel"), "chest", ChestMenu.class);
    }

    private static String store(String what) {
        boolean all = what.isEmpty() || what.matches(".*\\b(?:everything|all|stuff|items|things|it)\\b.*");
        List<String> items = all ? List.of() : Words.items(what, false, Hands::real).getFirst();
        Predicate<ItemStack> fit = s -> all ? !s.isDamageableItem() && s.get(DataComponents.FOOD) == null : items.contains(Hands.id(s));
        chest();
        int moved = move(true, fit, Integer.MAX_VALUE);
        if (moved == 0) throw new Plan.Cannot("Nothing went in. I may not have it, or the chest is full");
        return "Stored " + moved + (moved == 1 ? " stack" : " stacks");
    }

    private static String take(int count, String what) {
        List<String> items = Words.items(what.replaceFirst("\\s+(?:from|out of) .*$", ""), false, Hands::real).getFirst();
        chest();
        int moved = move(false, s -> items.contains(Hands.id(s)), count == 0 ? 64 : count);
        if (moved == 0) throw new Plan.Cannot("That chest has no " + what);
        return "Took " + moved;
    }

    private static int move(boolean mine, Predicate<ItemStack> fit, int most) {
        int moved = 0;
        List<Integer> slots = see(me -> me.containerMenu.slots.stream().filter(s -> s.container instanceof net.minecraft.world.entity.player.Inventory == mine && s.hasItem() && fit.test(s.getItem())).map(s -> s.index).toList());
        for (int slot : slots) {
            if (moved >= most) break;
            int size = see(me -> me.containerMenu.getSlot(slot).getItem().getCount());
            act(me -> Hands.click(mc, me, slot, 0, ContainerInput.QUICK_MOVE));
            ticks(1);
            moved += size - see(me -> me.containerMenu.getSlot(slot).getItem().getCount());
        }
        close();
        return moved;
    }

    private static String drop(int count, String what) {
        List<String> items = Words.items(what, false, Hands::real).getFirst();
        close();
        int left = count == 0 ? Integer.MAX_VALUE : count, dropped = 0;
        while (left > 0) {
            int slot = see(me -> Hands.slot(me.inventoryMenu, true, s -> items.contains(Hands.id(s))));
            if (slot < 0) break;
            int size = see(me -> me.inventoryMenu.getSlot(slot).getItem().getCount());
            boolean whole = size <= left;
            act(me -> Hands.click(mc, me, slot, whole ? 1 : 0, ContainerInput.THROW));
            left -= whole ? size : 1;
            dropped += whole ? size : 1;
            ticks(1);
        }
        if (dropped == 0) throw new Plan.Cannot("I don't have " + what);
        return "Dropped " + dropped;
    }

    private static String look(String rest) {
        Matcher by = Pattern.compile("(\\d+)").matcher(rest);
        float turn = by.find() ? Float.parseFloat(by.group(1)) : rest.contains("around") ? 180 : rest.matches(".*\\b(?:up|down)\\b.*") ? 45 : 90;
        LivingEntity who = rest.startsWith("at ") ? who(rest.substring(3).replaceFirst("^the ", "")) : null;
        Vec3 at = see(me -> {
            if (who != null) return who.getEyePosition();
            float yaw = me.getYRot(), pitch = 0;
            if (rest.contains("left")) yaw -= turn;
            else if (rest.contains("right") || rest.contains("around")) yaw += turn;
            else if (rest.contains("up")) pitch = Math.max(-89, me.getXRot() - turn);
            else if (rest.contains("down")) pitch = Math.min(89, me.getXRot() + turn);
            else if (rest.matches("(?:to the )?(?:north|south|east|west)")) yaw = bearing(me, rest.replaceFirst("^to the ", ""));
            else throw new Plan.Cannot("Say look left, right, up, down, around or at something near");
            return me.getEyePosition().add(Vec3.directionFromRotation(pitch, yaw).scale(20));
        });
        Reflex.hold = true;
        aim(at);
        Reflex.hold = false;
        return "Looking " + rest;
    }

    private static String self(String verb) {
        if (verb.equals("hit")) {
            Object aimed = on(() -> mc.hitResult);
            if (aimed instanceof EntityHitResult hit) act(me -> {
                mc.gameMode.attack(me, hit.getEntity());
                me.swing(InteractionHand.MAIN_HAND, SwingAnimation.DEFAULT, true);
            });
            else if (aimed instanceof BlockHitResult hit && see(me -> !mc.level.getBlockState(hit.getBlockPos()).isAir())) clear(hit.getBlockPos());
            else throw new Plan.Cannot("There is nothing in reach");
            return "Hit it";
        }
        KeyMapping key = verb.equals("jump") ? mc.options.keyJump : verb.equals("use") ? mc.options.keyUse : mc.options.keyShift;
        act(me -> key.setDown(true));
        try {
            ticks(verb.equals("sneak") ? 40 : 3);
        } finally {
            mc.submit(() -> key.setDown(false));
        }
        return "Done";
    }

    private static String say(String text) {
        act(me -> {
            if (text.startsWith("/")) me.connection.sendCommand(text.substring(1));
            else me.connection.sendChat(text);
        });
        return text.startsWith("/") ? "Ran the command" : "Said it";
    }

    private static String save(String rest) {
        String name = rest.replaceFirst("^(?:this|here|that)?\\s*(?:place|spot)?\\s*(?:as|is)?\\s*(?:my )?", "").strip();
        if (name.isEmpty()) name = "home";
        TreeMap<String, BlockPos> all = places();
        all.put(name, see(LocalPlayer::blockPosition));
        JsonObject out = new JsonObject();
        all.forEach((key, at) -> out.addProperty(key, at.getX() + " " + at.getY() + " " + at.getZ()));
        try {
            Files.writeString(book(), out.toString());
        } catch (IOException e) {
            throw new Plan.Cannot("I couldn't save that place");
        }
        return "Saved this place as " + name;
    }

    private static Path book() {
        String world = on(() -> mc.hasSingleplayerServer() ? mc.getSingleplayerServer().getWorldData().getLevelName() : mc.getCurrentServer().ip);
        return Link.home.resolve("minecraft-places-" + world.replaceAll("[^A-Za-z0-9]+", "-") + ".json");
    }

    private static TreeMap<String, BlockPos> places() {
        TreeMap<String, BlockPos> out = new TreeMap<>();
        Path file = book();
        if (!Files.exists(file)) return out;
        try {
            JsonParser.parseString(Files.readString(file)).getAsJsonObject().entrySet().forEach(one -> {
                String[] at = one.getValue().getAsString().split(" ");
                out.put(one.getKey(), new BlockPos(Integer.parseInt(at[0]), Integer.parseInt(at[1]), Integer.parseInt(at[2])));
            });
        } catch (IOException | RuntimeException e) {
            Link.LOG.warn("Couldn't read {}", file, e);
        }
        return out;
    }

    private static String spot(BlockPos at) {
        return at.getX() + " " + at.getY() + " " + at.getZ();
    }

    private static String state() {
        LocalPlayer me = mc.player;
        if (me == null || mc.level == null) return "Minecraft is open but no world is loaded";
        List<String> out = new ArrayList<>();
        long time = mc.level.getOverworldClockTime();
        out.add("Health " + Math.round(me.getHealth()) + "/20, food " + me.getFoodData().getFoodLevel() + "/20, at " + spot(me.blockPosition()) + " in " + mc.level.getBiome(me.blockPosition()).unwrapKey().map(k -> k.identifier().getPath().replace('_', ' ')).orElse("an unknown place") + ", " + mc.level.dimension().identifier().getPath().replace("the_", "") + ", day " + time / 24000 + (mc.level.isDarkOutside() ? " night" : " daytime"));
        out.add("Carrying " + Words.list(Hands.counts(me).entrySet().stream().map(e -> e.getValue() + " " + e.getKey().replace('_', ' ')).toList()));
        out.add("Wearing " + Words.list(Stream.of(EquipmentSlot.HEAD, EquipmentSlot.CHEST, EquipmentSlot.LEGS, EquipmentSlot.FEET).map(me::getItemBySlot).filter(s -> !s.isEmpty()).map(s -> Hands.id(s).replace('_', ' ')).toList()));
        Map<String, Integer> close = new TreeMap<>();
        for (Entity one : mc.level.entitiesForRendering()) if (one instanceof LivingEntity && one != me && me.distanceTo(one) < 32) close.merge(one instanceof Player ? one.getName().getString() : Hands.id(one).replace('_', ' '), 1, Integer::sum);
        out.add("Near: " + Words.list(close.entrySet().stream().map(e -> e.getValue() + " " + e.getKey()).toList()));
        out.add(busy() ? "Doing now: " + doing : last.isEmpty() ? "Doing nothing" : "Last job: " + last);
        if (!allowed()) out.add("This is a server that isn't on the allowed list, so playing for you is off here");
        return String.join(". ", out) + ".";
    }
}
