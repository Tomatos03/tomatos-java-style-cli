class A {
    void f() {
        List<Long> distinct = categoryIds.stream()
                                         .distinct()
                                         .toList();
    }
}
