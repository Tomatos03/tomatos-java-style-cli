class A {
    Map<String, List<Map<String, Integer>>> field;
    List<? extends Comparable<? super String>> wild;
    <T, R> R map(T input, Function<T, R> fn) {
        return fn.apply(input);
    }
}
