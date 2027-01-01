package com.w1z4r_d.loadinggames.games;

/**
 * The picture that the panel lies on. It is fitted into the game window and keeps its proportions;
 * all places are in its own coordinates.
 *
 * @param free          what the panel may cover
 * @param covered       what the panel has to cover completely, because a half of it would look
 *                      broken. If there is nothing like that, any empty area inside of {@code free}
 * @param fadeMillis    how long the panel dissolves into the finished screen. That has to be over
 *                      before the screen itself starts to disappear
 * @param searchSeconds how long to wait for the game window to appear, unless the loading ends before
 * @param alwaysBlack   the background is black whatever the options of the game say
 */
public record LoadingScreen(
        int width, int height, Area free, Area covered, int fadeMillis, int searchSeconds, boolean alwaysBlack) {
    public record Area(int left, int top, int right, int bottom) {}

    /** The order is the same as in window.rs. */
    int[] numbers() {
        return new int[] {
            width, height,
            free.left, free.top, free.right, free.bottom,
            covered.left, covered.top, covered.right, covered.bottom,
            fadeMillis, searchSeconds,
        };
    }
}
