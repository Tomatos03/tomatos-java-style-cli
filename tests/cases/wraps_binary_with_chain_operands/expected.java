class A {
    boolean m() {
        return specs.stream().filter(x -> x.active()).collect(Collectors.toList()).size() > 0
                       && other.stream().filter(y -> y.ok()).count() > 0
                       && third.stream().map(z -> z.name()).count() > 0;
    }
}
