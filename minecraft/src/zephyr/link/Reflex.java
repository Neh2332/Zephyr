package zephyr.link;

import baritone.api.pathing.goals.GoalNear;
import baritone.api.pathing.goals.GoalRunAway;
import baritone.api.process.IBaritoneProcess;
import baritone.api.process.PathingCommand;
import baritone.api.process.PathingCommandType;
import java.util.Set;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.util.Mth;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.monster.Creeper;
import net.minecraft.world.entity.monster.Enemy;
import net.minecraft.world.item.component.SwingAnimation;
import net.minecraft.world.phys.Vec3;

final class Reflex implements IBaritoneProcess {
    enum Mode { NONE, EAT, FIGHT, FLEE, HOLD }

    private static final Set<String> LEAVE = Set.of("enderman", "zombified_piglin", "piglin", "warden");
    private static final Set<String> ARCHERS = Set.of("skeleton", "stray", "bogged", "pillager", "witch");
    private static final int LOW = 9, WELL = 15;
    static volatile LivingEntity prey;
    static volatile boolean hold;
    static volatile Mode mode = Mode.NONE;
    private static LivingEntity foe;
    private static Vec3 aim;
    private static boolean driving, eating, weary;

    static boolean interrupting() {
        return mode == Mode.EAT || mode == Mode.FLEE || mode == Mode.FIGHT && foe != prey;
    }

    static void look(Vec3 at) {
        aim = at;
    }

    static void clear() {
        prey = null;
        hold = weary = false;
        mode = Mode.NONE;
        aim = null;
        foe = null;
        Minecraft mc = Minecraft.getInstance();
        release(mc);
    }

    private static void release(Minecraft mc) {
        if (driving) for (KeyMapping key : new KeyMapping[] {mc.options.keyUp, mc.options.keySprint, mc.options.keyJump}) key.setDown(false);
        if (eating) mc.options.keyUse.setDown(false);
        driving = eating = false;
    }

    static void tick(Minecraft mc, LocalPlayer me) {
        weary = me.getHealth() < (weary || crowd(mc, me) > 2 ? WELL : LOW);
        foe = threat(mc, me);
        boolean hungry = !me.isCreative() && Hands.food(me) >= 0 && me.getFoodData().needsFood();
        boolean safe = foe != null && me.distanceTo(foe) > 7 && !ARCHERS.contains(Hands.id(foe));
        boolean blowing = foe instanceof Creeper c && c.getSwellDir() > 0 && me.distanceTo(c) < 5;
        Mode next;
        if (weary && hungry && (foe == null || safe)) next = Mode.EAT;
        else if (foe != null && (weary || blowing)) next = Mode.FLEE;
        else if (foe != null) next = Mode.FIGHT;
        else if (hungry && (me.getFoodData().getFoodLevel() <= 14 || me.getHealth() < 14 || eating && me.isUsingItem())) next = Mode.EAT;
        else if (prey != null && prey.isAlive() && !weary) {
            next = Mode.FIGHT;
            foe = prey;
        } else next = hold ? Mode.HOLD : Mode.NONE;
        if (next != mode) release(mc);
        mode = next;
        if (interrupting() && me.containerMenu != me.inventoryMenu) me.closeContainer();
        if (mode == Mode.FIGHT) fight(mc, me);
        else if (mode == Mode.EAT) eat(mc, me);
        else if (aim != null && !interrupting()) turn(me, aim);
    }

    static boolean fit(LocalPlayer me) {
        return !weary && (me.getHealth() >= WELL || me.getFoodData().getFoodLevel() < 18 && Hands.food(me) < 0);
    }

    static boolean foolish(LivingEntity mob) {
        return mob instanceof Creeper || LEAVE.contains(Hands.id(mob));
    }

    private static int crowd(Minecraft mc, LocalPlayer me) {
        int count = 0;
        for (Entity one : mc.level.entitiesForRendering()) if (one instanceof Enemy && one.isAlive() && me.distanceTo(one) < 7 && !LEAVE.contains(Hands.id(one))) count++;
        return count;
    }

    private static LivingEntity threat(Minecraft mc, LocalPlayer me) {
        if (me.isCreative()) return null;
        LivingEntity hit = me.getLastHurtByMob();
        if (hit instanceof Enemy && hit.isAlive() && me.tickCount - me.getLastHurtByMobTimestamp() < 100 && me.distanceTo(hit) < 14 && me.hasLineOfSight(hit)) return hit;
        double reach = weary ? 14 : 5;
        LivingEntity best = null;
        for (Entity one : mc.level.entitiesForRendering())
            if (one instanceof LivingEntity mob && one instanceof Enemy && mob.isAlive() && me.distanceTo(mob) < reach && !LEAVE.contains(Hands.id(mob)) && me.hasLineOfSight(mob) && (best == null || me.distanceTo(mob) < me.distanceTo(best))) best = mob;
        return best;
    }

    private static double gap(LocalPlayer me, Entity to) {
        Vec3 eye = me.getEyePosition();
        return Math.sqrt(to.getBoundingBox().distanceToSqr(eye));
    }

    private static void fight(Minecraft mc, LocalPlayer me) {
        double gap = gap(me, foe);
        boolean seen = me.hasLineOfSight(foe);
        if (gap > 6 || !seen) {
            if (driving) release(mc);
            return;
        }
        Hands.weapon(mc, me);
        double off = turn(me, foe.position().add(0, foe.getBbHeight() * 0.7, 0));
        boolean close = gap < 2.4;
        driving = true;
        mc.options.keyUp.setDown(!close);
        mc.options.keySprint.setDown(!close);
        mc.options.keyJump.setDown(!close && me.horizontalCollision && me.onGround());
        if (gap < me.entityInteractionRange() - 0.1 && off < 20 && me.getAttackStrengthScale(0.5f) > 0.95f) {
            mc.gameMode.attack(me, foe);
            me.swing(InteractionHand.MAIN_HAND, SwingAnimation.DEFAULT, true);
        }
    }

    private static void eat(Minecraft mc, LocalPlayer me) {
        int slot = Hands.food(me);
        if (!me.isUsingItem() && !Hands.select(mc, me, slot)) return;
        eating = true;
        mc.options.keyUse.setDown(true);
        if (me.getXRot() > 30) me.setXRot(me.getXRot() - 10);
    }

    static double turn(LocalPlayer me, Vec3 at) {
        Vec3 way = at.subtract(me.getEyePosition());
        float yaw = (float) Math.toDegrees(Math.atan2(way.z, way.x)) - 90;
        float pitch = (float) -Math.toDegrees(Math.atan2(way.y, way.horizontalDistance()));
        float dy = Mth.wrapDegrees(yaw - me.getYRot()), dp = pitch - me.getXRot();
        double off = Math.hypot(dy, dp);
        double part = off < 3 ? 1 : Math.min(0.55, 40 / off);
        me.setYRot(me.getYRot() + (float) (dy * part));
        me.setXRot(Mth.clamp(me.getXRot() + (float) (dp * part), -90, 90));
        return off * (1 - part);
    }

    @Override
    public boolean isActive() {
        return mode != Mode.NONE;
    }

    @Override
    public PathingCommand onTick(boolean failed, boolean safe) {
        LocalPlayer me = Minecraft.getInstance().player;
        LivingEntity other = foe;
        if (mode == Mode.FLEE && other != null) return new PathingCommand(new GoalRunAway(16, other.blockPosition()), PathingCommandType.REVALIDATE_GOAL_AND_PATH);
        if (mode == Mode.FIGHT && other != null && (gap(me, other) > 6 || !me.hasLineOfSight(other))) return new PathingCommand(new GoalNear(other.blockPosition(), 2), PathingCommandType.REVALIDATE_GOAL_AND_PATH);
        return new PathingCommand(null, PathingCommandType.REQUEST_PAUSE);
    }

    @Override
    public boolean isTemporary() {
        return true;
    }

    @Override
    public void onLostControl() {}

    @Override
    public double priority() {
        return 100;
    }

    @Override
    public String displayName0() {
        return "Zephyr " + mode;
    }
}
