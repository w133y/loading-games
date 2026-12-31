package com.w1z4r_d.loadinggames.benchmark;

import java.io.IOException;
import java.lang.management.ManagementFactory;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.client.Minecraft;
import net.neoforged.api.distmarker.Dist;
import net.neoforged.fml.common.Mod;
import net.neoforged.neoforge.client.event.ClientTickEvent;
import net.neoforged.neoforge.common.NeoForge;

/**
 * Writes how long the game took from the JVM start to the end of the loading screen, then quits.
 * Installed in both halves of the comparison, so it affects them equally. See tools/bench.py.
 */
@Mod(value = "loadinggames_benchmark", dist = Dist.CLIENT)
public final class BenchmarkMod {
    private boolean done;

    public BenchmarkMod() {
        NeoForge.EVENT_BUS.addListener(this::onTick);
    }

    private void onTick(ClientTickEvent.Post event) {
        var minecraft = Minecraft.getInstance();
        if (done || minecraft.getOverlay() != null) {
            return;
        }
        done = true;
        var millis = ManagementFactory.getRuntimeMXBean().getUptime();
        try {
            Files.writeString(Path.of("benchmark.txt"), Long.toString(millis));
        } catch (IOException e) {
            throw new IllegalStateException(e);
        }
        minecraft.stop();
    }
}
