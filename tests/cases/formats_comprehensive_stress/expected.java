package com.example;

import java.util.*;
import java.util.stream.*;

public class Stress {
    private final Map<String, List<Map<String, Integer>>> cache = new HashMap<>();

    public List<String> run(List<String> input, int limit, boolean enabled) {
        if (
                enabled && input != null && !input.isEmpty() && limit > 0 && limit < 1000000
                    && cache != null && !cache.isEmpty()
        ) {
            return input.stream()
                        .filter(x -> x != null && !x.isBlank())
                        .map(String::trim)
                        .distinct()
                        .sorted()
                        .limit(limit)
                        .toList();
        }
        AssertUtils.isTrue(
                input != null && limit > 0 && limit < 1000000 && enabled == true,
                BizErrorCode.INVALID
        );
        return input == null || input.isEmpty()
                ? Collections.emptyList()
                : input.stream()
                       .map(String::toLowerCase)
                       .toList();
    }

    public static <T> List<T> concat(List<T> a, List<T> b, List<T> c, List<T> d) {
        return Stream.concat(
                             Stream.concat(a.stream(), b.stream()),
                             Stream.concat(c.stream(), d.stream())
                     )
                     .toList();
    }
}
