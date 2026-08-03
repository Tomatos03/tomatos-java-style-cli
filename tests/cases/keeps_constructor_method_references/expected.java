class A {
    Object f(java.util.List<String> codes, java.util.List<java.util.function.Supplier<B>> s) {
        java.util.function.Supplier<B> supplier = B::new;
        java.util.function.Function<String, B> fn = com.foo.Bar::new;
        return codes.stream()
                    .map(B::<String>new)
                    .collect(java.util.stream.Collectors.toList());
    }
}
