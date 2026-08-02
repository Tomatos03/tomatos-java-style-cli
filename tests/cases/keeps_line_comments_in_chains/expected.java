class A {
    Object m() {
        return specs.stream()
                // filter active
                .filter(x -> x.active())
                // collect
                .collect(Collectors.toList());
    }
}
