class A {
    Object m(List<String> list) {
        return list.<String>stream().filter(x -> x.length() > 0)
                                    .map(String::toUpperCase)
                                    .collect(Collectors.toList());
    }
}
